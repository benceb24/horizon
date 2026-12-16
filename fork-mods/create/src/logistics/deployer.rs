//! The deployer (`DeployerBlockEntity`, `DeployerHandler`, `BeltDeployerCallbacks`): a hand
//! that reaches two blocks out every cycle (`timer` 1000 down by `clamp(|rpm| * 2, 8, 512)` a
//! tick, out, back, a 500 wait), using its item on what is there as a player would (the
//! engine's fake player: block use, the item's `useOn`, placing blocks, the item's `use`), or,
//! punching, hitting entities and breaking blocks over several cycles. Facing down onto a belt
//! or depot, it applies `create:deploying` and `create:item_application` recipes to the item
//! held there. Its item goes in and out through the item capability (`DeployerItemHandler`),
//! items it can't keep go to its overflow.
//!
//! Not ported: sandpaper polishing, sequenced assembly, fist bumps, tool mining speed (punching
//! breaks blocks at an empty hand's speed), the wrench's mode switch is the only way to punch.

use mod_api::{
    BlockHit, Compound, Hand, ItemResource, ItemStack, LevelRef, PlayerAction, PlayerActionSetup,
    ResourceHandler, ServerHost, Tag, Transaction,
};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{f32_tag, get_bool, get_i32};
use crate::processing::items;
use crate::processing::recipes::{Book, Recipe};

use super::filter;

pub const STATE: &str = "State";
pub const MODE: &str = "Mode";
pub const TIMER: &str = "Timer";
pub const POWERED: &str = "Powered";
pub const HELD: &str = "HeldItem";
pub const OVERFLOW: &str = "Overflow";
pub const REACH: &str = "Reach";
/// Create's saved fake player inventory: read once into `HeldItem` and `Overflow`.
const INVENTORY: &str = "Inventory";
// The port's own: Create keeps the block being broken in its fake player.
const BREAKING: &str = "BreakingPos";
const PROGRESS: &str = "BreakingProgress";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    Expanding,
    Retracting,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Waiting => "WAITING",
            State::Expanding => "EXPANDING",
            State::Retracting => "RETRACTING",
        }
    }

    pub fn of(nbt: &Compound) -> State {
        match nbt.get(&STATE.into()) {
            Some(Tag::String(s)) if s.to_string_lossy() == "EXPANDING" => State::Expanding,
            Some(Tag::String(s)) if s.to_string_lossy() == "RETRACTING" => State::Retracting,
            _ => State::Waiting,
        }
    }
}

/// Whether the deployer punches: only when its data says `PUNCH`. Create's block entity starts as
/// `USE` and always writes its mode, so a deployer with no mode in its data (set by a command,
/// printed by a schematicannon, put down by a contraption) uses, as a fresh one does in Create.
/// One edge differs: Create reads a `/setblock` tag that has other keys but no `Mode` as `PUNCH`
/// (`readEnum` takes the first value); the port can't tell that tag from a fresh deployer.
pub fn punching(nbt: &Compound) -> bool {
    matches!(nbt.get(&MODE.into()), Some(Tag::String(s)) if s.to_string_lossy() == "PUNCH")
}

/// The deployer item: a placed deployer starts using (`DeployerBlockEntity.mode`'s default).
pub struct DeployerItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for DeployerItem {
    fn on_block_placed_by(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnBlockPlacedByEvent<'_>,
    ) {
        let Some(level) = event
            .placer
            .and_then(|p| host.player(p.uuid()))
            .and_then(|p| p.level(&*host))
        else {
            return;
        };
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let mut c = Compound::new();
        c.insert(MODE.into(), Tag::String("USE".into()));
        let _ = entity.merge_data(host, c);
    }
}

/// `getTimerSpeed`.
pub fn timer_speed(speed: f32) -> i32 {
    if speed == 0.0 {
        0
    } else {
        (speed * 2.0).abs().clamp(8.0, 512.0) as i32
    }
}

fn stack_of(host: &dyn mod_api::Host, t: Option<&Tag>) -> Option<ItemStack> {
    match t? {
        Tag::Compound(c) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

pub fn held(host: &dyn mod_api::Host, nbt: &Compound) -> Option<ItemStack> {
    stack_of(host, nbt.get(&HELD.into()))
}

/// The hand, kept also as Create keeps its fake player's inventory (`Inventory`, slot 0).
pub fn set_held(host: &dyn mod_api::Host, nbt: &mut Compound, stack: Option<&ItemStack>) {
    let saved = stack.and_then(|s| s.to_nbt(host));
    let mut inv = Vec::new();
    if let Some(mut c) = saved.clone() {
        c.insert("Slot".into(), Tag::Byte(0));
        inv.push(Tag::Compound(c));
    }
    nbt.insert(HELD.into(), Tag::Compound(saved.unwrap_or_default()));
    nbt.insert(INVENTORY.into(), Tag::List(inv));
}

pub fn overflow(host: &dyn mod_api::Host, nbt: &Compound) -> Vec<ItemStack> {
    match nbt.get(&OVERFLOW.into()) {
        Some(Tag::List(l)) => l.iter().filter_map(|t| stack_of(host, Some(t))).collect(),
        _ => Vec::new(),
    }
}

pub fn set_overflow(host: &dyn mod_api::Host, nbt: &mut Compound, stacks: &[ItemStack]) {
    nbt.insert(
        OVERFLOW.into(),
        Tag::List(
            stacks
                .iter()
                .filter_map(|s| s.to_nbt(host).map(Tag::Compound))
                .collect(),
        ),
    );
}

fn facing(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Dir {
    level
        .block_property(host, pos, "facing")
        .and_then(|f| Dir::parse(&f))
        .unwrap_or(Dir::Down)
}

fn add(p: [i32; 3], d: Dir, n: i32) -> [i32; 3] {
    let v = d.normal();
    [p[0] + v[0] * n, p[1] + v[1] * n, p[2] + v[2] * n]
}

fn id_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|b| b.id(host)).unwrap_or_default()
}

/// A belt or depot two below a downward deployer (`TransportedItemStackHandlerBehaviour`).
fn processes_below(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], f: Dir) -> bool {
    f == Dir::Down
        && matches!(
            id_at(host, level, add(pos, f, 2)).as_str(),
            "create:belt" | "create:depot"
        )
}

/// `getRecipe`: the deploying, then item application recipe for `stack` under `held`.
pub fn recipe_for(
    host: &dyn mod_api::Host,
    book: &Book,
    stack: &ItemStack,
    held: &ItemStack,
) -> Option<Recipe> {
    let tags = items::HostTags(host);
    let (item, hand) = (items::item_id(host, stack), items::item_id(host, held));
    // Sand paper polishes first (`SandPaperItem` held).
    if crate::processing::sandpaper::is_sand_paper(&hand)
        && let Some(r) = crate::processing::sandpaper::recipe_for(host, book, &item)
    {
        return Some(r);
    }
    if let Some(r) = crate::processing::assembly::deploying_step(host, stack, held) {
        return Some(r);
    }
    ["create:deploying", "create:item_application"]
        .into_iter()
        .flat_map(|k| book.of(host, k).iter().cloned().collect::<Vec<_>>())
        .find(|r| {
            r.ingredients.len() == 2
                && !r.manual_only()
                && r.ingredients[0].test(&item, &tags)
                && r.ingredients[1].test(&hand, &tags)
        })
}

/// `BeltDeployerCallbacks.onItemReceived` (`holding` false) and `whenItemHeld` (true): whether
/// the deployer at `deployer` holds `stack` on the belt under it.
pub fn belt_holds(
    host: &dyn mod_api::Host,
    book: &Book,
    level: LevelRef,
    deployer: [i32; 3],
    stack: &ItemStack,
    holding: bool,
) -> bool {
    let Some(data) = crate::kinetics::world::block_data(host, level, deployer) else {
        return false;
    };
    if crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED) == 0.0
        || facing(host, level, deployer) != Dir::Down
    {
        return false;
    }
    if !holding {
        if punching(&data) {
            return false;
        }
        if State::of(&data) != State::Waiting {
            return true;
        }
        if get_bool(&data, POWERED) {
            return false;
        }
    }
    let Some(h) = held(host, &data) else {
        return true;
    };
    recipe_for(host, book, stack, &h).is_some()
        // `whenItemHeld`: a waiting deployer locked by redstone lets the item go.
        && !(holding && State::of(&data) == State::Waiting && get_bool(&data, POWERED))
}

#[derive(Default)]
pub struct Out {
    pub changed: bool,
    pub sync: Vec<[i32; 3]>,
}

/// `DeployerBlockEntity.tick` on the server.
pub fn tick(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    speed: f32,
    nbt: &mut Compound,
) -> Out {
    let mut out = Out::default();
    // `initHandler`: a saved fake player's inventory becomes the hand and the overflow.
    if nbt.get(&HELD.into()).is_none()
        && let Some(Tag::List(inv)) = nbt.get(&INVENTORY.into()).cloned()
    {
        let mut hand = None;
        let mut rest = overflow(&*host, nbt);
        for t in inv {
            let Tag::Compound(c) = t else { continue };
            let slot = get_i32(&c, "Slot");
            let Some(s) = ItemStack::from_nbt(&*host, &c) else {
                continue;
            };
            if slot == 0 {
                hand = Some(s);
            } else {
                rest.push(s);
            }
        }
        set_held(&*host, nbt, hand.as_ref());
        set_overflow(&*host, nbt, &rest);
        out.changed = true;
    }
    // `redstoneUpdate`.
    let powered = if super::take_redstone_change(level.dimension_id(), pos) {
        level.has_neighbor_signal(&*host, pos)
    } else {
        get_bool(nbt, POWERED)
    };
    if powered != get_bool(nbt, POWERED) {
        nbt.insert(POWERED.into(), Tag::Byte(powered as i8));
        out.changed = true;
    }
    if speed == 0.0 {
        return out;
    }
    let f = facing(&*host, level, pos);
    let state = State::of(nbt);
    let mut timer = get_i32(nbt, TIMER);
    // `BeltDeployerCallbacks.whenItemHeld` starts a waiting deployer at once.
    if state == State::Waiting && !powered && processes_below(&*host, level, pos, f) {
        let below = add(pos, f, 2);
        if let Some(h) = held(&*host, nbt)
            && let Some(item) = held_below(&*host, level, below)
            && recipe_for(&*host, book, &item, &h).is_some()
        {
            start(host, level, pos, f, nbt);
            out.changed = true;
            return out;
        }
    }
    if timer > 0 {
        timer -= timer_speed(speed);
        nbt.insert(TIMER.into(), Tag::Int(timer));
        out.changed = true;
        return out;
    }
    match state {
        State::Waiting => {
            let hand = held(&*host, nbt);
            let mut extra = overflow(&*host, nbt);
            if !extra.is_empty() {
                nbt.insert(TIMER.into(), Tag::Int(timer_speed(speed) * 10));
                out.changed = true;
                return out;
            }
            // A held item the filter refuses goes to the overflow.
            if let Some(h) = hand.clone()
                && let Some(fl) = filter::of_nbt(nbt)
                && !filter::test(&*host, &fl, &h)
            {
                extra.push(h);
                set_held(&*host, nbt, None);
                set_overflow(&*host, nbt, &extra);
                nbt.insert(TIMER.into(), Tag::Int(timer_speed(speed) * 10));
                out.changed = true;
                return out;
            }
            if !punching(nbt) && !should_activate(&*host, level, pos, f, hand.as_ref()) {
                nbt.insert(TIMER.into(), Tag::Int(timer_speed(speed) * 10));
                out.changed = true;
                return out;
            }
            if powered {
                return out;
            }
            start(host, level, pos, f, nbt);
            out.changed = true;
        }
        State::Expanding => {
            activate(host, book, level, pos, f, nbt, &mut out);
            nbt.insert(STATE.into(), Tag::String(State::Retracting.name().into()));
            nbt.insert(TIMER.into(), Tag::Int(1000));
            out.changed = true;
        }
        State::Retracting => {
            nbt.insert(STATE.into(), Tag::String(State::Waiting.name().into()));
            nbt.insert(TIMER.into(), Tag::Int(500));
            out.changed = true;
        }
    }
    out
}

/// `DeployerHandler.shouldActivate`.
pub fn should_activate(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    f: Dir,
    hand: Option<&ItemStack>,
) -> bool {
    let target = add(pos, f, 2);
    if let Some(h) = hand {
        let id = items::item_id(host, h);
        if id_at(host, level, target) == id && id != "minecraft:air" {
            return false;
        }
        if processes_below(host, level, pos, f) {
            return false;
        }
    }
    true
}

/// `start`: out, as far as the block two ahead lets it (`reach`, for drawing).
fn start(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], f: Dir, nbt: &mut Compound) {
    let target = add(pos, f, 2);
    let empty = level
        .block_state(&*host, target)
        .and_then(|s| {
            level
                .block_shape(&*host, s, target, mod_api::BlockShapeKind::Outline)
        })
        .is_none_or(|b| b.is_empty());
    nbt.insert(STATE.into(), Tag::String(State::Expanding.name().into()));
    nbt.insert(REACH.into(), f32_tag(if empty { 1.25 } else { 0.5 }));
    nbt.insert(TIMER.into(), Tag::Int(1000));
}

/// The stack a processor would work on two below: the depot's, or the belt part's held one.
fn held_below(host: &dyn mod_api::Host, level: LevelRef, below: [i32; 3]) -> Option<ItemStack> {
    match id_at(host, level, below).as_str() {
        "create:depot" => crate::processing::depot::read_slots(host, level, below, 1)?
            .into_iter()
            .next()
            .flatten(),
        "create:belt" => super::belt::held_stack(host, level, below),
        _ => None,
    }
}

/// The deployer's fake player (`DeployerFakePlayer`), one per deployer.
fn fake(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<mod_api::PlayerRef> {
    let h = |v: i32, k: u64| (v as u32 as u64).wrapping_mul(k);
    let lo = h(pos[0], 0x9E37_79B9) ^ h(pos[1], 0x85EB_CA6B) ^ h(pos[2], 0xC2B2_AE35);
    let uuid = (0xC4EA_7E00_DE91_04E5_u128 << 64) | lo as u128;
    host.fake_player(level, uuid, "Deployer")
}

/// `activate`.
fn activate(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    pos: [i32; 3],
    f: Dir,
    nbt: &mut Compound,
    out: &mut Out,
) {
    let clicked = add(pos, f, 2);
    if processes_below(&*host, level, pos, f) {
        apply_below(host, book, level, clicked, nbt, out);
        return;
    }
    let center = [
        pos[0] as f64 + 0.5,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.5,
    ];
    act(host, level, center, f, clicked, pos, nbt, out);
}

/// `DeployerHandler.activate`: the fake player keyed by `key` stands at `center` facing `f`
/// and uses (or punches with) `HeldItem` from `nbt` on `clicked`; `nbt` takes back what it
/// holds after (`HeldItem`, `Overflow`) and, punching, the block it is breaking
/// (`BreakingPos`, `BreakingProgress`). A deployer on a contraption acts through it too
/// (`DeployerMovementBehaviour.activate`).
#[allow(clippy::too_many_arguments)]
pub fn act(
    host: &mut dyn ServerHost,
    level: LevelRef,
    center: [f64; 3],
    f: Dir,
    clicked: [i32; 3],
    key: [i32; 3],
    nbt: &mut Compound,
    out: &mut Out,
) {
    let pos = key;
    let Some(player) = fake(host, level, pos) else {
        return;
    };
    let n = f.normal();
    let along = |k: f64| {
        [
            center[0] + n[0] as f64 * k,
            center[1] + n[1] as f64 * k,
            center[2] + n[2] as f64 * k,
        ]
    };
    let (yaw, pitch) = match f {
        Dir::Up => (0.0, -90.0),
        Dir::Down => (0.0, 90.0),
        Dir::South => (0.0, 0.0),
        Dir::West => (90.0, 0.0),
        Dir::North => (180.0, 0.0),
        Dir::East => (270.0, 0.0),
    };
    let hand = held(&*host, nbt);
    let setup = PlayerActionSetup::new(hand.clone(), along(1.0), yaw, pitch, false);
    let punch = punching(nbt);
    // Entities in the block two ahead.
    let lo = [clicked[0] as f64, clicked[1] as f64, clicked[2] as f64];
    let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
    let entities = level.entities_in(&*host, lo, hi).unwrap_or_default();
    let mut results = Vec::new();
    if let Some(&target) = entities.first() {
        let action = if punch {
            PlayerAction::Attack { target }
        } else {
            PlayerAction::InteractOn {
                hand: Hand::Main,
                target,
                location: [0.0, 0.5, 0.0],
            }
        };
        if let Ok(r) = player.perform_action_scoped(host, action, setup.clone()) {
            let done = punch || matches!(r.outcome, mod_api::ActionOutcome::Consumed);
            results.push(r);
            if done {
                return finish(host, nbt, results, out);
            }
        }
    }
    let state = level.block_state(&*host, clicked);
    let solid = state.is_some_and(|s| {
        level
            .block_shape(&*host, s, clicked, mod_api::BlockShapeKind::Outline)
            .is_some_and(|b| !b.is_empty())
    });
    let face = [-n[0], -n[1], -n[2]];
    let point = if solid { along(1.5) } else { along(2.5) };
    if punch {
        if !solid || hand.is_none() {
            nbt.remove(&BREAKING.into());
            nbt.remove(&PROGRESS.into());
            return;
        }
        // `getDestroyProgress * 16`, added up over cycles.
        let Some(s) = state else { return };
        let facts = mod_api::HostBlockStates::block_states(&*host);
        let hardness = facts.destroy_speed(s).unwrap_or(-1.0);
        if hardness < 0.0 {
            return;
        }
        let correct = !facts.requires_correct_tool(s).unwrap_or(false)
            || hand
                .as_ref()
                .is_some_and(|h| facts.is_correct_tool_for_drops(s, h).unwrap_or(false));
        let step = if hardness == 0.0 {
            1.0
        } else {
            // A fake player is never on the ground: a fifth of the speed.
            1.0 / 5.0 / hardness / if correct { 30.0 } else { 100.0 } * 16.0
        };
        let before = match (nbt.get(&BREAKING.into()), nbt.get(&PROGRESS.into())) {
            (Some(Tag::IntArray(p)), Some(_)) if p.len() == 3 && [p[0], p[1], p[2]] == clicked => {
                crate::kinetics::world::get_f32(nbt, PROGRESS)
            }
            _ => 0.0,
        };
        let progress = before + step;
        let crack = crate::processing::tree_saw::breaker_id(pos);
        if progress >= 1.0 {
            let _ = level.set_break_progress(host, crack, clicked, -1);
            nbt.remove(&BREAKING.into());
            nbt.remove(&PROGRESS.into());
            if let Ok(r) = player.perform_action_scoped(
                host,
                PlayerAction::BreakBlock { pos: clicked },
                setup,
            ) {
                results.push(r);
            }
            return finish(host, nbt, results, out);
        }
        nbt.insert(BREAKING.into(), Tag::IntArray(clicked.to_vec().into()));
        nbt.insert(PROGRESS.into(), f32_tag(progress));
        // `DeployerHandler.activate`: `destroyBlockProgress(id, pos, (int) (progress * 10) - 1)`.
        let _ = level.set_break_progress(host, crack, clicked, (progress * 10.0) as i32 - 1);
        return;
    }
    // `DeployerHandler.activate` ray-traces through an empty cell: the use lands on the face of
    // the block beyond it (a deployer facing the ground places on it).
    let beyond = add(clicked, f, 1);
    let target = if !solid
        && level.block_state(&*host, beyond).is_some_and(|s| {
            level
                .block_shape(&*host, s, beyond, mod_api::BlockShapeKind::Outline)
                .is_some_and(|b| !b.is_empty())
        }) {
        beyond
    } else {
        clicked
    };
    let hit = BlockHit::new(point, face, false);
    match player.perform_action_scoped(
        host,
        PlayerAction::UseOn {
            hand: Hand::Main,
            pos: target,
            hit,
        },
        setup.clone(),
    ) {
        Ok(r) if matches!(r.outcome, mod_api::ActionOutcome::Consumed) => {
            results.push(r);
        }
        Ok(mut r)
            if r.held.as_ref().is_some_and(|h| {
                crate::processing::sandpaper::is_sand_paper(&items::item_id(&*host, h))
            }) =>
        {
            // Sand paper's own use, in `ItemUseWorld`: it polishes an item lying there at once.
            if let Some(paper) = r.held.clone()
                && let Some(left) = polish_lying(host, level, center, f, &paper, nbt)
            {
                r.held = left;
            }
            results.push(r);
        }
        Ok(r) => {
            // Nothing took the click: the item's own use.
            let setup = PlayerActionSetup::new(r.held.clone(), along(1.0), yaw, pitch, false);
            let other = r.other.clone();
            if hand.is_some()
                && let Ok(mut r2) = player.perform_action_scoped(
                    host,
                    PlayerAction::UseItem { hand: Hand::Main },
                    setup,
                )
            {
                r2.other.extend(other);
                results.push(r2);
            } else {
                results.push(r);
            }
        }
        Err(_) => {}
    }
    finish(host, nbt, results, out)
}

/// `SandPaperItem.use` from a deployer (`DeployerHandler.ItemUseWorld`: the look ray stops on
/// the cell beyond the target, so it hits 2.5 ahead of the centre) and the `finishUsingItem` that
/// follows at once: the first polishable item lying within a block of that point and 3 of the
/// fake player (1.515625 ahead) is polished by one; the result goes to the overflow, the paper
/// wears by one, and it sands (`SANDING_SHORT` 0.25, the crumbs from `Particle`). Returns the
/// paper's new stack (`None`: it broke) when something was polished.
fn polish_lying(
    host: &mut dyn ServerHost,
    level: LevelRef,
    center: [f64; 3],
    f: Dir,
    paper: &ItemStack,
    nbt: &mut Compound,
) -> Option<Option<ItemStack>> {
    use crate::processing::sandpaper;
    let n = f.normal();
    let along = |k: f64| [0, 1, 2].map(|i| center[i] + n[i] as f64 * k);
    let (hit, eye) = (along(2.5), along(1.515625));
    let lo = hit.map(|v| v - 1.0);
    let hi = hit.map(|v| v + 1.0);
    for e in level.entities_in(&*host, lo, hi).unwrap_or_default() {
        let Some(item) = host.item_entity(e) else { continue };
        let Some(stack) = item.stack(&*host) else { continue };
        let Some(ep) = e.position(&*host) else { continue };
        let d = (0..3).map(|i| (ep[i] - eye[i]).powi(2)).sum::<f64>().sqrt();
        let Some(recipe) = sandpaper::recipe_for(&*host, &Book, &items::item_id(&*host, &stack)) else {
            continue;
        };
        if d > 3.0 {
            continue;
        }
        if stack.count() <= 1 {
            let _ = e.discard(host);
        } else {
            let mut rest = stack.clone();
            let _ = rest.set_count(stack.count() - 1);
            let _ = item.set_stack(host, rest);
        }
        let mut one = stack.clone();
        let _ = one.set_count(1);
        let polished = recipe
            .results
            .first()
            .and_then(|o| items::stack_of(&*host, &o.item, o.count))
            .unwrap_or_else(|| one.clone());
        let mut extra = overflow(&*host, nbt);
        extra.push(polished);
        set_overflow(&*host, nbt, &extra);
        let reach = crate::kinetics::world::get_f32(nbt, REACH);
        let pos = center.map(|v| v.floor() as i32);
        crate::fx::machines::deployer_sanding(host, level, pos, false);
        crate::fx::machines::sand_crumbs(host, level, along(f64::from(reach) + 1.0), &one);
        return Some(crate::processing::application::hurt(&*host, paper, 1));
    }
    None
}

/// The fake player's hand and other stacks after an action become the deployer's.
fn finish(
    host: &mut dyn ServerHost,
    nbt: &mut Compound,
    results: Vec<mod_api::ScopedActionResult>,
    out: &mut Out,
) {
    let Some(last) = results.last() else { return };
    let mut extra = overflow(&*host, nbt);
    for r in &results {
        extra.extend(r.other.iter().cloned());
    }
    set_held(&*host, nbt, last.held.as_ref());
    set_overflow(&*host, nbt, &extra);
    out.changed = true;
}

/// `BeltDeployerCallbacks.activate`: the recipe on one of the stack held below.
fn apply_below(
    host: &mut dyn ServerHost,
    book: &Book,
    level: LevelRef,
    below: [i32; 3],
    nbt: &mut Compound,
    out: &mut Out,
) {
    let Some(hand) = held(&*host, nbt) else { return };
    let Some(item) = held_below(&*host, level, below) else {
        return;
    };
    let Some(recipe) = recipe_for(&*host, book, &item, &hand) else {
        return;
    };
    let mut rng = items::Rng::new(
        (below[0] as u64).wrapping_mul(31) ^ (below[2] as u64).wrapping_mul(17) ^ item.count() as u64,
    );
    let outputs: Vec<ItemStack> = items::roll(&recipe.results, &mut rng)
        .into_iter()
        .filter_map(|(id, n)| items::stack_of(&*host, &id, n))
        .collect();
    let left = {
        let mut l = item.clone();
        (item.count() > 1 && l.set_count(item.count() - 1).is_ok()).then_some(l)
    };
    let ok = match id_at(&*host, level, below).as_str() {
        "create:belt" => super::belt::convert_held(host, level, below, left, outputs),
        _ => crate::processing::depot::replace_held(host, level, below, left, outputs),
    };
    if !ok {
        return;
    }
    out.sync.push(
        super::belt::controller_of(&*host, level, below)
            .map(|(s, _, _)| s)
            .unwrap_or(below),
    );
    let sanding = crate::processing::sandpaper::is_sand_paper(&items::item_id(&*host, &hand));
    let mut emptied = false;
    if !recipe.keep_held {
        let mut h = hand;
        let next = if crate::processing::application::damageable(&*host, &h) {
            // `hurtAndBreak(1)`: worn, gone once it breaks.
            crate::processing::application::hurt(&*host, &h, 1)
        } else if h.count() > 1 {
            let _ = h.set_count(h.count() - 1);
            Some(h)
        } else {
            None
        };
        emptied = next.is_none();
        set_held(&*host, nbt, next.as_ref());
    }
    // `BeltDeployerCallbacks.activate`: the sounds at the deployer, the crumbs of what was on the
    // belt (`spawnedItemEffects`) where the hand reaches.
    let deployer = [below[0], below[1] + 2, below[2]];
    crate::fx::machines::belt_deployed(host, level, deployer, emptied, sanding);
    let reach = crate::kinetics::world::get_f32(nbt, REACH);
    let c = deployer.map(|v| v as f64 + 0.5);
    crate::fx::machines::sand_crumbs(host, level, [c[0], c[1] - f64::from(reach) - 1.0, c[2]], &item);
    out.changed = true;
}

/// `DeployerItemHandler`: the overflow's stacks (extract only), then the hand.
pub struct DeployerItems {
    pub level: LevelRef,
    pub pos: [i32; 3],
}

impl DeployerItems {
    fn data(&self, host: &dyn mod_api::Host) -> Option<Compound> {
        host.block_entity(self.level, self.pos)?.data(host)
    }

    fn write(&self, host: &mut dyn ServerHost, data: Compound) -> bool {
        let Some(e) = host.block_entity(self.level, self.pos) else {
            return false;
        };
        e.merge_data(host, data).is_ok()
    }

    fn slot(&self, host: &dyn mod_api::Host, index: usize) -> Option<ItemStack> {
        let data = self.data(host)?;
        let extra = overflow(host, &data);
        if index < extra.len() {
            extra.into_iter().nth(index)
        } else {
            held(host, &data)
        }
    }
}

impl ResourceHandler<ItemResource> for DeployerItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.data(&*host)
            .map_or(1, |d| overflow(&*host, &d).len() + 1)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.slot(&*host, index).map(|s| ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(&*host, index).map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64)
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(data) = self.data(&*host) else {
            return 0;
        };
        if index < overflow(&*host, &data).len() {
            return 0;
        }
        if let Some(fl) = filter::of_nbt(&data)
            && !filter::test(&*host, &fl, resource.as_stack())
        {
            return 0;
        }
        let cap = self.capacity(host, index, resource);
        let (count, went) = match held(&*host, &data) {
            None => (0, amount.min(cap)),
            Some(s) if resource.matches(&s) => (s.count(), amount.min(cap.saturating_sub(s.count()))),
            Some(_) => return 0,
        };
        if went == 0 {
            return 0;
        }
        let Some(stack) = resource.to_stack(count + went) else {
            return 0;
        };
        let mut c = Compound::new();
        set_held(&*host, &mut c, Some(&stack));
        if self.write(host, c) { went } else { 0 }
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(data) = self.data(&*host) else {
            return 0;
        };
        let mut extra = overflow(&*host, &data);
        let mut c = Compound::new();
        let took = if index < extra.len() {
            let s = &mut extra[index];
            if !resource.matches(s) {
                return 0;
            }
            let took = amount.min(s.count());
            if took == s.count() {
                extra.remove(index);
            } else {
                let _ = s.set_count(s.count() - took);
            }
            set_overflow(&*host, &mut c, &extra);
            took
        } else {
            let Some(mut h) = held(&*host, &data) else {
                return 0;
            };
            // A held item matching the filter stays.
            if let Some(fl) = filter::of_nbt(&data)
                && filter::test(&*host, &fl, &h)
            {
                return 0;
            }
            if !resource.matches(&h) {
                return 0;
            }
            let took = amount.min(h.count());
            if took == h.count() {
                set_held(&*host, &mut c, None);
            } else {
                let _ = h.set_count(h.count() - took);
                set_held(&*host, &mut c, Some(&h));
            }
            took
        };
        if self.write(host, c) { took } else { 0 }
    }
}

/// `DeployerBlock.useItemOn` on the back of the deployer (more than 0.75 from its front face's
/// centre): the player's and the deployer's items swap. `onWrenched` there switches the mode.
pub fn on_use(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
) -> Option<mod_api::InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let f = facing(&*host, level, click.pos);
    let n = f.normal();
    // `DeployerBlock.useItemOn`/`onWrenched`: measured from the back face's centre, a click
    // 0.75 or more along the facing is on the front (the hand's side).
    let back = [
        click.pos[0] as f64 + 0.5 - n[0] as f64 * 0.5,
        click.pos[1] as f64 + 0.5 - n[1] as f64 * 0.5,
        click.pos[2] as f64 + 0.5 - n[2] as f64 * 0.5,
    ];
    let along = (0..3)
        .map(|i| (click.hit.point[i] - back[i]) * n[i] as f64)
        .sum::<f64>()
        .abs();
    if along < 0.75 {
        return None;
    }
    let entity = host.block_entity(level, click.pos)?;
    let data = entity.data(&*host)?;
    let mine = held(&*host, &data);
    let theirs = click.stack.cloned();
    if click
        .stack
        .is_some_and(|s| s.item().id(&*host) == "create:wrench")
    {
        let mut c = Compound::new();
        c.insert(
            MODE.into(),
            Tag::String(if punching(&data) { "USE" } else { "PUNCH" }.into()),
        );
        let _ = entity.merge_data(host, c);
        return Some(mod_api::InteractionResult::Success);
    }
    if mine.is_none() && theirs.is_none() {
        return Some(mod_api::InteractionResult::Success);
    }
    let player = host.player(click.player)?;
    let mut c = Compound::new();
    set_held(&*host, &mut c, theirs.as_ref());
    let _ = entity.merge_data(host, c);
    let _ = mod_api::LivingRef::new(player.entity()).set_hand_item(host, click.hand, mine);
    Some(mod_api::InteractionResult::Success)
}
