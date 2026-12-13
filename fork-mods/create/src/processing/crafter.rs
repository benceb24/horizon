//! Mechanical crafters (`MechanicalCrafterBlockEntity`, `RecipeGridHandler`): each holds one
//! item; when every crafter of a connected chain has one (or a slot cover), or a redstone pulse
//! starts it, the items travel along the arrows (`pointing`) crafter by crafter, gathered into a
//! grid, and the last crafter crafts: a regular crafting recipe first
//! (`allowRegularCraftingInCrafter`), else `create:mechanical_crafting`. The result goes into the
//! inventory or belt the last crafter points at, or drops in front.
//!
//! Saved as Create saves it: `Inventory`, `GroupedItems.Grid` (`x`, `y`, `item`), `Phase`,
//! `CountDown`, `Cover`; connected inputs in `logistics::more::crafter_input`.

use mod_api::serde_json::Value;
use mod_api::{Compound, Host, InteractionResult, ItemStack, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{block_data, bool_tag, get_bool, get_f32, get_i32, SPEED};
use crate::processing::items::{self, HostTags};
use crate::processing::recipes::{self, Ingredient, TagCheck};

pub const INVENTORY: &str = "Inventory";
pub const GROUPED: &str = "GroupedItems";
pub const PHASE: &str = "Phase";
pub const COUNTDOWN: &str = "CountDown";
pub const COVER: &str = "Cover";
const POWERED: &str = "WasPowered";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Accepting,
    Assembling,
    Exporting,
    Waiting,
    Crafting,
    Inserting,
}

impl Phase {
    const ALL: [(Phase, &'static str); 7] = [
        (Phase::Idle, "IDLE"),
        (Phase::Accepting, "ACCEPTING"),
        (Phase::Assembling, "ASSEMBLING"),
        (Phase::Exporting, "EXPORTING"),
        (Phase::Waiting, "WAITING"),
        (Phase::Crafting, "CRAFTING"),
        (Phase::Inserting, "INSERTING"),
    ];
    pub fn of(nbt: &Compound) -> Phase {
        let name = match nbt.get(&PHASE.into()) {
            Some(Tag::String(s)) => s.to_string_lossy().to_string(),
            _ => String::new(),
        };
        Phase::ALL.iter().find(|(_, n)| *n == name).map_or(Phase::Idle, |(p, _)| *p)
    }
    fn name(self) -> &'static str {
        Phase::ALL.iter().find(|(p, _)| *p == self).map_or("IDLE", |(_, n)| n)
    }
}

/// `Pointing`, in Create's enum order (`cycle`).
const POINTINGS: [&str; 4] = ["up", "left", "down", "right"];

fn clockwise(d: Dir) -> Dir {
    match d {
        Dir::North => Dir::East,
        Dir::East => Dir::South,
        Dir::South => Dir::West,
        Dir::West => Dir::North,
        other => other,
    }
}

/// `getTargetDirection`: where a crafter facing `facing` with `pointing` hands its items.
pub fn target_dir(facing: Dir, pointing: &str) -> Dir {
    match pointing {
        "down" => Dir::Down,
        "left" => clockwise(facing),
        "right" => clockwise(clockwise(clockwise(facing))),
        _ => Dir::Up,
    }
}

/// `pointingFromFacing`: the arrow pointing to `face` for a crafter facing `facing`.
pub fn pointing_from_facing(face: Dir, facing: Dir) -> &'static str {
    let positive = facing.positive();
    match face {
        Dir::Down => "up",
        Dir::East | Dir::North => {
            if positive {
                "left"
            } else {
                "right"
            }
        }
        Dir::West | Dir::South => {
            if positive {
                "right"
            } else {
                "left"
            }
        }
        Dir::Up => "down",
    }
}

/// The next pointing on a wrench click on the front (`state.cycle(POINTING)`).
pub fn next_pointing(p: &str) -> &'static str {
    let i = POINTINGS.iter().position(|x| *x == p).unwrap_or(0);
    POINTINGS[(i + 1) % 4]
}

fn add(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// A crafter's facing and pointing, when `pos` holds one.
fn crafter(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Dir, String)> {
    if level.block(host, pos)?.id(host) != "create:mechanical_crafter" {
        return None;
    }
    let facing = Dir::parse(&level.block_property(host, pos, "facing")?)?;
    let pointing = level.block_property(host, pos, "pointing").unwrap_or_else(|| "up".into());
    Some((facing, pointing))
}

/// `getTargetingCrafter`: the crafter this one points at, facing the same way.
fn targeting(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let (facing, pointing) = crafter(host, level, pos)?;
    let t = add(pos, target_dir(facing, &pointing));
    let (tf, _) = crafter(host, level, t)?;
    (tf == facing).then_some(t)
}

/// `getPrecedingCrafters`: the crafters beside this one pointing at it, facing the same way.
fn preceding(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let Some((facing, pointing)) = crafter(host, level, pos) else {
        return Vec::new();
    };
    let own = target_dir(facing, &pointing);
    let mut out = Vec::new();
    for d in Dir::ALL {
        if d.axis() == facing.axis() || d == own {
            continue;
        }
        let p = add(pos, d);
        let Some((nf, np)) = crafter(host, level, p) else { continue };
        if target_dir(nf, &np) == d.opposite() && nf == facing {
            out.push(p);
        }
    }
    out
}

fn slot(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    let Some(Tag::Compound(inv)) = nbt.get(&INVENTORY.into()) else {
        return None;
    };
    let Some(Tag::List(list)) = inv.get(&"Items".into()) else {
        return None;
    };
    list.iter().find_map(|t| match t {
        Tag::Compound(c) => ItemStack::from_nbt(host, c),
        _ => None,
    })
}

fn set_slot(host: &dyn Host, nbt: &mut Compound, stack: Option<&ItemStack>) {
    let mut inv = Compound::new();
    let mut list = Vec::new();
    if let Some(s) = stack
        && let Some(mut c) = s.to_nbt(host)
    {
        c.insert("Slot".into(), Tag::Int(0));
        list.push(Tag::Compound(c));
    }
    inv.insert("Items".into(), Tag::List(list));
    inv.insert("Size".into(), Tag::Int(1));
    nbt.insert(INVENTORY.into(), Tag::Compound(inv));
}

type Grid = Vec<((i32, i32), ItemStack)>;

fn grid(host: &dyn Host, nbt: &Compound) -> Grid {
    let Some(Tag::Compound(g)) = nbt.get(&GROUPED.into()) else {
        return Vec::new();
    };
    let Some(Tag::List(list)) = g.get(&"Grid".into()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let Some(Tag::Compound(item)) = c.get(&"item".into()) else {
                return None;
            };
            let stack = ItemStack::from_nbt(host, item)?;
            Some(((get_i32(c, "x"), get_i32(c, "y")), stack))
        })
        .collect()
}

fn set_grid(host: &dyn Host, nbt: &mut Compound, g: &Grid) {
    let list = g
        .iter()
        .filter_map(|((x, y), s)| {
            let mut c = Compound::new();
            c.insert("x".into(), Tag::Int(*x));
            c.insert("y".into(), Tag::Int(*y));
            c.insert("item".into(), Tag::Compound(s.to_nbt(host)?));
            Some(Tag::Compound(c))
        })
        .collect();
    let mut gc = Compound::new();
    gc.insert("Grid".into(), Tag::List(list));
    nbt.insert(GROUPED.into(), Tag::Compound(gc));
}

fn set_phase(nbt: &mut Compound, phase: Phase, countdown: i32) {
    nbt.insert(PHASE.into(), Tag::String(phase.name().into()));
    nbt.insert(COUNTDOWN.into(), Tag::Int(countdown));
}

/// `getCountDownSpeed`.
fn countdown_speed(rpm: f32) -> i32 {
    if rpm == 0.0 { 0 } else { (rpm.abs() as i32).clamp(4, 250) }
}

/// Data of another crafter (the one ticking passes its own).
struct Chain<'a> {
    me: [i32; 3],
    mine: &'a mut Compound,
}

impl Chain<'_> {
    fn read(&self, host: &dyn Host, level: LevelRef, p: [i32; 3]) -> Option<Compound> {
        if p == self.me {
            Some(self.mine.clone())
        } else {
            block_data(host, level, p)
        }
    }
    fn write(&mut self, host: &mut dyn ServerHost, level: LevelRef, p: [i32; 3], data: Compound) {
        if p == self.me {
            *self.mine = data;
        } else if let Some(e) = host.block_entity(level, p) {
            let _ = e.merge_data(host, data);
        }
    }
}

/// `getAllCraftersOfChainIf`: the whole chain, or None when it loops, or when `test` fails for
/// one (unless `powered`) or for all.
fn chain_if(
    host: &dyn Host,
    level: LevelRef,
    root: [i32; 3],
    ch: &Chain<'_>,
    test: &dyn Fn(&Compound) -> bool,
    powered: bool,
) -> Option<Vec<[i32; 3]>> {
    let mut out = Vec::new();
    let mut frontier = vec![(root, None::<[i32; 3]>)];
    let (mut empty, mut all_empty) = (false, true);
    while !frontier.is_empty() {
        let (current, last) = frontier.remove(0);
        if out.contains(&current) {
            return None;
        }
        let data = ch.read(host, level, current).unwrap_or_default();
        if test(&data) {
            all_empty = false;
        } else {
            empty = true;
        }
        out.push(current);
        if let Some(t) = targeting(host, level, current)
            && Some(t) != last
        {
            frontier.push((t, Some(current)));
        }
        for p in preceding(host, level, current) {
            if Some(p) != last {
                frontier.push((p, Some(current)));
            }
        }
    }
    if empty && !powered || all_empty { None } else { Some(out) }
}

fn has_item(host: &dyn Host) -> impl Fn(&Compound) -> bool + '_ {
    move |d: &Compound| slot(host, d).is_some()
}

/// `checkCompletedRecipe` and `begin`.
fn check_completed(host: &mut dyn ServerHost, level: LevelRef, ch: &mut Chain<'_>, powered: bool, rpm: f32) -> bool {
    if rpm == 0.0 {
        return false;
    }
    let me = ch.me;
    let chain = {
        let h: &dyn Host = &*host;
        let item = has_item(h);
        let test = |d: &Compound| item(d) || !powered && get_bool(d, COVER);
        chain_if(h, level, me, ch, &test, powered)
    };
    let Some(chain) = chain else { return false };
    for p in chain {
        let mut d = ch.read(&*host, level, p).unwrap_or_default();
        let g: Grid = slot(&*host, &d).map(|s| vec![((0, 0), s)]).unwrap_or_default();
        set_grid(&*host, &mut d, &g);
        set_slot(&*host, &mut d, None);
        if preceding(&*host, level, p).is_empty() {
            set_phase(&mut d, Phase::Assembling, 1);
        } else {
            set_phase(&mut d, Phase::Accepting, 0);
        }
        ch.write(host, level, p, d);
    }
    true
}

/// `eject` of every crafter in the chain (`ejectWholeGrid`).
fn eject_whole_grid(host: &mut dyn ServerHost, level: LevelRef, ch: &mut Chain<'_>) {
    let me = ch.me;
    let chain = {
        let h: &dyn Host = &*host;
        chain_if(h, level, me, ch, &|_| true, false)
    };
    let Some(chain) = chain else { return };
    for p in chain {
        let mut d = ch.read(&*host, level, p).unwrap_or_default();
        let facing = crafter(&*host, level, p).map(|(f, _)| f.normal()).unwrap_or([0; 3]);
        let at = [
            p[0] as f64 + 0.5 + facing[0] as f64 * 0.75,
            p[1] as f64 + 0.5 + facing[1] as f64 * 0.75,
            p[2] as f64 + 0.5 + facing[2] as f64 * 0.75,
        ];
        let mut stacks: Vec<ItemStack> = grid(&*host, &d).into_iter().map(|(_, s)| s).collect();
        stacks.extend(slot(&*host, &d));
        for s in stacks {
            let _ = level.spawn_item(host, at[0], at[1], at[2], s, 10);
        }
        set_grid(&*host, &mut d, &Vec::new());
        set_slot(&*host, &mut d, None);
        let cd = get_i32(&d, COUNTDOWN);
        set_phase(&mut d, Phase::Idle, cd);
        ch.write(host, level, p, d);
    }
}

/// `continueIfAllPrecedingFinished`.
fn continue_if_all_preceding(host: &mut dyn ServerHost, level: LevelRef, ch: &mut Chain<'_>, at: [i32; 3]) {
    let all = preceding(&*host, level, at)
        .into_iter()
        .all(|p| ch.read(&*host, level, p).is_some_and(|d| Phase::of(&d) == Phase::Waiting));
    if all {
        let mut d = ch.read(&*host, level, at).unwrap_or_default();
        set_phase(&mut d, Phase::Assembling, 1);
        ch.write(host, level, at, d);
    }
}

/// The crafting grid `MechanicalCraftingInput.of` makes: rows from the top, trimmed to the
/// items.
fn input(host: &dyn Host, g: &Grid) -> Option<(usize, usize, Vec<Option<String>>)> {
    let filled: Vec<_> = g.iter().filter(|(_, s)| s.count() > 0).collect();
    if filled.is_empty() {
        return None;
    }
    let min_x = filled.iter().map(|((x, _), _)| *x).min()?;
    let max_x = filled.iter().map(|((x, _), _)| *x).max()?;
    let min_y = filled.iter().map(|((_, y), _)| *y).min()?;
    let max_y = filled.iter().map(|((_, y), _)| *y).max()?;
    let (w, h) = ((max_x - min_x + 1) as usize, (max_y - min_y + 1) as usize);
    let mut cells = Vec::with_capacity(w * h);
    for row in 0..h as i32 {
        for col in 0..w as i32 {
            let at = (col + min_x, max_y - row);
            cells.push(filled.iter().find(|(p, _)| *p == at).map(|(_, s)| items::item_id(host, s)));
        }
    }
    Some((w, h, cells))
}

/// A shaped pattern trimmed as `ShapedRecipePattern` trims it.
pub(crate) fn pattern(json: &Value) -> Option<(usize, usize, Vec<Option<Ingredient>>)> {
    let key = json.get("key")?.as_object()?;
    let rows: Vec<Vec<char>> = json
        .get("pattern")?
        .as_array()?
        .iter()
        .map(|r| r.as_str().unwrap_or("").chars().collect())
        .collect();
    let width = rows.iter().map(Vec::len).max()?;
    let blank = |c: char| c == ' ';
    let used_rows: Vec<usize> = (0..rows.len()).filter(|r| rows[*r].iter().any(|c| !blank(*c))).collect();
    let used_cols: Vec<usize> = (0..width)
        .filter(|c| rows.iter().any(|r| r.get(*c).is_some_and(|ch| !blank(*ch))))
        .collect();
    let (r0, r1) = (*used_rows.first()?, *used_rows.last()?);
    let (c0, c1) = (*used_cols.first()?, *used_cols.last()?);
    let mut cells = Vec::new();
    for r in r0..=r1 {
        for c in c0..=c1 {
            let ch = rows[r].get(c).copied().unwrap_or(' ');
            cells.push(if blank(ch) {
                None
            } else {
                let one = mod_api::serde_json::json!({"type": "x", "ingredients": [key.get(&ch.to_string())?]});
                Some(recipes::parse("x", &one)?.ingredients.into_iter().next()?)
            });
        }
    }
    Some((c1 - c0 + 1, r1 - r0 + 1, cells))
}

fn shaped_matches(
    pat: &(usize, usize, Vec<Option<Ingredient>>),
    inp: &(usize, usize, Vec<Option<String>>),
    mirrored: bool,
    tags: &dyn TagCheck,
) -> bool {
    let (pw, ph, pc) = pat;
    let (w, h, cells) = inp;
    if pw != w || ph != h {
        return false;
    }
    let try_one = |mirror: bool| {
        (0..*h).all(|r| {
            (0..*w).all(|c| {
                let pcol = if mirror { w - 1 - c } else { c };
                match (&pc[r * pw + pcol], &cells[r * w + c]) {
                    (None, None) => true,
                    (Some(i), Some(item)) => i.test(item, tags),
                    _ => false,
                }
            })
        })
    };
    try_one(false) || mirrored && try_one(true)
}

fn result_of(json: &Value) -> Option<(String, u32)> {
    let r = json.get("result")?;
    Some((
        r.get("id")?.as_str()?.to_owned(),
        r.get("count").and_then(Value::as_u64).unwrap_or(1) as u32,
    ))
}

/// `tryToApplyRecipe`: a regular crafting recipe, else a mechanical crafting one.
pub fn apply_recipe(host: &dyn Host, g: &Grid) -> Option<ItemStack> {
    let inp = input(host, g)?;
    let tags = HostTags(host);
    for r in host.recipes_of_type("minecraft:crafting").iter() {
        let kind = r.json.get("type").and_then(Value::as_str).unwrap_or("");
        let ok = match kind {
            "minecraft:crafting_shaped" => pattern(&r.json).is_some_and(|p| shaped_matches(&p, &inp, true, &tags)),
            "minecraft:crafting_shapeless" => {
                let Some(parsed) = recipes::parse(&r.id, &r.json) else { continue };
                let mut left: Vec<&String> = inp.2.iter().flatten().collect();
                parsed.ingredients.len() == left.len()
                    && parsed.ingredients.iter().all(|i| {
                        match left.iter().position(|item| i.test(item, &tags)) {
                            Some(k) => {
                                left.remove(k);
                                true
                            }
                            None => false,
                        }
                    })
            }
            _ => false,
        };
        if ok && !r.id.ends_with("_manual_only") {
            let (id, n) = result_of(&r.json)?;
            return items::stack_of(host, &id, n);
        }
    }
    for r in host.recipes_of_type("create:mechanical_crafting").iter() {
        let mirrored = r.json.get("accept_mirrored").and_then(Value::as_bool).unwrap_or(true);
        if pattern(&r.json).is_some_and(|p| shaped_matches(&p, &inp, mirrored, &tags)) {
            let (id, n) = result_of(&r.json)?;
            return items::stack_of(host, &id, n);
        }
    }
    None
}

/// Where the last crafter puts its result: `tryInsert` into the inventory (or belt) it points
/// at; true when nothing is left.
fn try_insert(host: &mut dyn ServerHost, level: LevelRef, ch: &mut Chain<'_>) -> bool {
    let me = ch.me;
    let Some((facing, pointing)) = crafter(&*host, level, me) else {
        return false;
    };
    let dir = target_dir(facing, &pointing);
    let target = add(me, dir);
    let is_belt = level.block(&*host, target).is_some_and(|b| b.id(&*host) == "create:belt");
    let mut g = grid(&*host, ch.mine);
    let mut left: Grid = Vec::new();
    for (p, s) in g.drain(..) {
        let rest = if is_belt {
            crate::logistics::belt::insert_from_side(host, level, target, dir.opposite(), s, 0.0, false)
        } else {
            crate::logistics::inventory::insert_in_order(
                host,
                level,
                target,
                Some(crate::logistics::funnel::api_dir(dir.opposite())),
                s,
                false,
            )
        };
        if let Some(r) = rest {
            left.push((p, r));
        }
    }
    set_grid(&*host, ch.mine, &left);
    left.is_empty()
}

fn has_target_inventory(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some((facing, pointing)) = crafter(&*host, level, pos) else {
        return false;
    };
    let target = add(pos, target_dir(facing, &pointing));
    level.block(&*host, target).is_some_and(|b| b.id(&*host) == "create:belt")
        || crate::logistics::inventory::has_items(
            host,
            level,
            target,
            Some(crate::logistics::funnel::api_dir(target_dir(facing, &pointing).opposite())),
        )
}

/// `MechanicalCrafterBlockEntity.tick` (with its 20-tick `lazyTick`) on the server. True when
/// its data changed.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound, game_time: i64) -> bool {
    let before = nbt.clone();
    crate::logistics::more::crafter_input::repair(host, level, pos, nbt);
    crate::logistics::more::crafter_ct::update(host, level, pos, nbt, game_time);
    let rpm = get_f32(nbt, SPEED);
    let mut ch = Chain { me: pos, mine: nbt };
    let phase = Phase::of(ch.mine);
    // `lazyTick`
    if game_time % 20 == 0 {
        if phase == Phase::Idle && slot(&*host, ch.mine).is_some() {
            check_completed(host, level, &mut ch, false, rpm);
        }
        if Phase::of(ch.mine) == Phase::Inserting && try_insert(host, level, &mut ch) {
            eject_whole_grid(host, level, &mut ch);
        }
    }
    let phase = Phase::of(ch.mine);
    if phase == Phase::Accepting {
        return *ch.mine != before;
    }
    let powered = level.has_neighbor_signal(&*host, pos);
    if powered != get_bool(ch.mine, POWERED) {
        ch.mine.insert(POWERED.into(), bool_tag(powered));
        if powered {
            check_completed(host, level, &mut ch, true, rpm);
        }
    }
    let speed = countdown_speed(rpm);
    let phase = Phase::of(ch.mine);
    let countdown = get_i32(ch.mine, COUNTDOWN);
    match phase {
        Phase::Assembling => {
            let next = countdown - speed;
            if next >= 0 {
                set_phase(ch.mine, phase, next);
            } else if targeting(&*host, level, pos).is_some() {
                let only_empty = grid(&*host, ch.mine).is_empty();
                set_phase(ch.mine, Phase::Exporting, if only_empty { 0 } else { 1000 });
            } else {
                let g = grid(&*host, ch.mine);
                match apply_recipe(&*host, &g) {
                    Some(result) => {
                        let mut out: Grid = vec![((0, 0), result)];
                        // Crafting remainders (buckets) ride along to the left.
                        for (i, (_, s)) in g.iter().enumerate() {
                            let id = items::item_id(&*host, s);
                            if id.ends_with("_bucket") && id != "minecraft:bucket"
                                && let Some(b) = items::stack_of(&*host, "minecraft:bucket", 1)
                            {
                                out.push(((i as i32 + 1, 0), b));
                            }
                        }
                        set_grid(&*host, ch.mine, &out);
                        set_phase(ch.mine, Phase::Crafting, 2000);
                        let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
                        level.play_sound(host, "create:mechanical_crafter_craft", c, mod_api::SoundSource::Blocks, 1.0, 1.0);
                    }
                    None => eject_whole_grid(host, level, &mut ch),
                }
            }
        }
        Phase::Exporting => {
            let next = countdown - speed;
            if next >= 0 {
                set_phase(ch.mine, phase, next);
            } else if let Some(t) = targeting(&*host, level, pos) {
                // `mergeOnto` the target's grid, shifted by the arrow.
                let pointing = level.block_property(&*host, pos, "pointing").unwrap_or_default();
                let (dx, dy) = match pointing.as_str() {
                    "left" => (1, 0),
                    "right" => (-1, 0),
                    "down" => (0, 1),
                    _ => (0, -1),
                };
                let mine = grid(&*host, ch.mine);
                let mut td = ch.read(&*host, level, t).unwrap_or_default();
                let mut tg = grid(&*host, &td);
                for ((x, y), s) in mine.iter().cloned() {
                    tg.retain(|(p, _)| *p != (x + dx, y + dy));
                    tg.push(((x + dx, y + dy), s));
                }
                set_grid(&*host, &mut td, &tg);
                ch.write(host, level, t, td);
                set_grid(&*host, ch.mine, &Vec::new());
                set_phase(ch.mine, Phase::Waiting, 0);
                if !mine.is_empty() {
                    crate::fx::machines::crafter_click(host, level, pos, tg.len());
                }
                continue_if_all_preceding(host, level, &mut ch, t);
            } else {
                eject_whole_grid(host, level, &mut ch);
            }
        }
        Phase::Crafting => {
            let next = countdown - speed;
            let result = grid(&*host, ch.mine).into_iter().find(|(p, _)| *p == (0, 0)).map(|(_, s)| s);
            crate::fx::machines::crafting(host, level, pos, countdown, next, result.as_ref());
            if next >= 0 {
                set_phase(ch.mine, phase, next);
            } else {
                set_phase(ch.mine, Phase::Inserting, 0);
                if !has_target_inventory(host, level, pos) || try_insert(host, level, &mut ch) {
                    eject_whole_grid(host, level, &mut ch);
                }
            }
        }
        Phase::Inserting => {
            let target_belt = crafter(&*host, level, pos).is_some_and(|(f, p)| {
                level
                    .block(&*host, add(pos, target_dir(f, &p)))
                    .is_some_and(|b| b.id(&*host) == "create:belt")
            });
            if target_belt && try_insert(host, level, &mut ch) {
                eject_whole_grid(host, level, &mut ch);
            }
        }
        _ => {}
    }
    *ch.mine != before
}

/// `MechanicalCrafterBlock.useItemOn` on the crafter's front: put an item in (one), take it
/// back, put on or take off a slot cover, or stop a running craft.
pub fn on_use(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    let (facing, _) = crafter(&*host, level, pos)?;
    if Dir::from_offset(click.hit.face)? != facing {
        return None;
    }
    let held = click.stack.map(|s| items::item_id(&*host, s));
    if matches!(held.as_deref(), Some("create:wrench" | "create:mechanical_arm")) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let mut data = entity.data(&*host).unwrap_or_default();
    let is_hand = held.is_none() && click.hand == mod_api::Hand::Main;
    let creative = host.player(click.player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    if Phase::of(&data) != Phase::Idle {
        let mut ch = Chain { me: pos, mine: &mut data };
        eject_whole_grid(host, level, &mut ch);
        let _ = entity.merge_data(host, data);
        return Some(InteractionResult::Success);
    }
    let in_slot = slot(&*host, &data);
    if let Some(stack) = click.stack
        && !is_hand
    {
        if held.as_deref() == Some("create:crafter_slot_cover") {
            if get_bool(&data, COVER) || in_slot.is_some() {
                return None;
            }
            data.insert(COVER.into(), bool_tag(true));
            let _ = entity.merge_data(host, data);
            if !creative {
                crate::processing::application::use_up(host, click.player, click.hand, stack);
            }
            return Some(InteractionResult::Success);
        }
        if in_slot.is_none() && !get_bool(&data, COVER) {
            let mut one = stack.clone();
            let _ = one.set_count(1);
            set_slot(&*host, &mut data, Some(&one));
            let _ = entity.merge_data(host, data);
            if !creative {
                crate::processing::application::use_up(host, click.player, click.hand, stack);
            }
            let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
            level.play_sound(host, "minecraft:entity.item_frame.add_item", c, mod_api::SoundSource::Blocks, 0.25, 0.5);
            return Some(InteractionResult::Success);
        }
    }
    match in_slot {
        None => {
            if get_bool(&data, COVER) {
                data.insert(COVER.into(), bool_tag(false));
                let _ = entity.merge_data(host, data);
                if !creative
                    && let Some(cover) = items::stack_of(&*host, "create:crafter_slot_cover", 1)
                    && let Some(p) = host.player(click.player)
                {
                    let _ = p.give_stack(host, cover);
                }
                return Some(InteractionResult::Success);
            }
            None
        }
        Some(s) => {
            if !is_hand && held.as_deref() != Some(items::item_id(&*host, &s).as_str()) {
                return None;
            }
            set_slot(&*host, &mut data, None);
            let _ = entity.merge_data(host, data);
            if let Some(p) = host.player(click.player) {
                let _ = p.give_stack(host, s);
            }
            Some(InteractionResult::Success)
        }
    }
}

/// What a crafter shows: the grid while crafting, else the item in its slot.
pub fn shown(host: &dyn Host, nbt: &Compound) -> Vec<((i32, i32), ItemStack)> {
    let g = grid(host, nbt);
    if !g.is_empty() {
        return g;
    }
    slot(host, nbt).map(|s| vec![((0, 0), s)]).unwrap_or_default()
}

/// The crafter's item capability (`Inventory`): one item, only while idle and uncovered.
pub struct CrafterItems {
    pub level: LevelRef,
    pub pos: [i32; 3],
}

impl CrafterItems {
    /// The crafter behind slot `index`: the group's members in Create's order
    /// (`ConnectedInput.getItemHandler`, a `CombinedInvWrapper` of one slot each).
    fn member(&self, host: &dyn Host, index: usize) -> Option<[i32; 3]> {
        crate::logistics::more::crafter_input::members(host, self.level, self.pos).get(index).copied()
    }
}

impl mod_api::ResourceHandler<mod_api::ItemResource> for CrafterItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        crate::logistics::more::crafter_input::members(&*host, self.level, self.pos).len()
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<mod_api::ItemResource> {
        let at = self.member(&*host, index)?;
        let d = block_data(&*host, self.level, at)?;
        slot(&*host, &d).map(|s| mod_api::ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.member(&*host, index)
            .and_then(|at| block_data(&*host, self.level, at))
            .and_then(|d| slot(&*host, &d))
            .map_or(0, |s| s.count())
    }
    fn capacity(&self, _host: &mut dyn ServerHost, _index: usize, _resource: &mod_api::ItemResource) -> u32 {
        1
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &mod_api::Transaction,
        index: usize,
        resource: &mod_api::ItemResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 {
            return 0;
        }
        let Some(at) = self.member(&*host, index) else { return 0 };
        let Some(mut d) = block_data(&*host, self.level, at) else {
            return 0;
        };
        if Phase::of(&d) != Phase::Idle || get_bool(&d, COVER) || slot(&*host, &d).is_some() {
            return 0;
        }
        let Some(one) = resource.to_stack(1) else { return 0 };
        set_slot(&*host, &mut d, Some(&one));
        if let Some(e) = host.block_entity(self.level, at) {
            let _ = e.merge_data(host, d);
        }
        crate::features::shared().kinetics.sync(self.level.dimension_id(), at);
        1
    }
    fn extract(
        &self,
        _host: &mut dyn ServerHost,
        _tx: &mod_api::Transaction,
        _index: usize,
        _resource: &mod_api::ItemResource,
        _amount: u32,
    ) -> u32 {
        // `forbidExtraction`.
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoTags;
    impl TagCheck for NoTags {
        fn item_in_tag(&self, _: &str, _: &str) -> bool {
            false
        }
    }

    #[test]
    fn arrows_point_as_create_turns_them() {
        // `getTargetDirection`: left turns clockwise from the facing, right the other way.
        assert_eq!(target_dir(Dir::North, "left"), Dir::East);
        assert_eq!(target_dir(Dir::North, "right"), Dir::West);
        assert_eq!(target_dir(Dir::South, "left"), Dir::West);
        assert_eq!(pointing_from_facing(Dir::Down, Dir::North), "up");
        assert_eq!(next_pointing("right"), "up");
    }

    #[test]
    fn a_trimmed_pattern_matches_the_trimmed_grid_unmirrored_only_when_asked() {
        let json: Value = mod_api::serde_json::from_str(
            r#"{"key":{"A":{"item":"a"},"B":{"item":"b"}},"pattern":[" AB "," A  "]}"#,
        )
        .unwrap();
        let p = pattern(&json).unwrap();
        assert_eq!((p.0, p.1), (2, 2));
        let grid = |cells: [&str; 4]| {
            (2, 2, cells.iter().map(|c| (!c.is_empty()).then(|| c.to_string())).collect::<Vec<_>>())
        };
        assert!(shaped_matches(&p, &grid(["a", "b", "a", ""]), false, &NoTags));
        assert!(!shaped_matches(&p, &grid(["b", "a", "", "a"]), false, &NoTags));
        assert!(shaped_matches(&p, &grid(["b", "a", "", "a"]), true, &NoTags));
    }
}
