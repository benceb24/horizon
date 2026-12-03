//! Brass tunnels (`BrassTunnelBlockEntity`): a brass tunnel with a side open takes the whole stack
//! riding into it (`setStackToDistribute`) and hands it out, two ticks later and then every 10
//! (`brassTunnelTimer`), to its outputs: its open sides first, then on along the belt, the
//! outputs with a filter before those without. Modes (`ScrollValue`): split, forced split, round
//! robin, forced round robin, prefer nearest, randomize (synchronize waits as split here). Each
//! side's filter (`Filters`, by `Side`) and a filtering block beside it (a brass funnel) pick
//! what goes that way.
//!
//! Not ported: tunnels side by side sharing their outputs (`connectedLeft`/`Right`), synchronize,
//! the flaps' animation.

use mod_api::{Compound, Direction, ItemStack, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world::{get_bool, get_i32};
use crate::logistics::belt::{self, Transported};

use super::filter;

pub const STACK: &str = "StackToDistribute";
pub const ENTERED: &str = "StackEnteredFrom";
pub const PROGRESS: &str = "DistributionProgress";
pub const PREVIOUS: &str = "PreviousIndex";
pub const MODE: &str = "ScrollValue";
const NEW: &str = "NewItemArrived";
const FILTERS: &str = "Filters";
/// `brassTunnelTimer`.
const TIMER: i32 = 10;

fn id_at(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block(host, pos).map(|b| b.id(host)).unwrap_or_default()
}

fn add(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// `Direction.get3DDataValue`.
fn data_value(d: Dir) -> i32 {
    match d {
        Dir::Down => 0,
        Dir::Up => 1,
        Dir::North => 2,
        Dir::South => 3,
        Dir::West => 4,
        Dir::East => 5,
    }
}

fn dir_name(d: Dir) -> &'static str {
    match d {
        Dir::Down => "DOWN",
        Dir::Up => "UP",
        Dir::North => "NORTH",
        Dir::South => "SOUTH",
        Dir::West => "WEST",
        Dir::East => "EAST",
    }
}

fn stack(host: &dyn mod_api::Host, nbt: &Compound) -> Option<ItemStack> {
    match nbt.get(&STACK.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

fn set_stack(host: &dyn mod_api::Host, nbt: &mut Compound, s: Option<&ItemStack>) {
    nbt.insert(
        STACK.into(),
        Tag::Compound(s.and_then(|s| s.to_nbt(host)).unwrap_or_default()),
    );
}

/// The filter stack on the tunnel's `side` (`SidedFilteringBehaviour`).
fn side_filter(nbt: &Compound, side: Dir) -> Option<Option<Compound>> {
    let Some(Tag::List(l)) = nbt.get(&FILTERS.into()) else {
        return None;
    };
    l.iter().find_map(|t| match t {
        Tag::Compound(c) if get_i32(c, "Side") == data_value(side) => Some(filter::of_nbt(c)),
        _ => None,
    })
}

/// `testFlapFilter`: the side's own filter, else a filtering block on that side.
fn flap_accepts(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &Compound,
    side: Dir,
    s: &ItemStack,
) -> bool {
    match side_filter(nbt, side) {
        Some(Some(f)) => filter::test(host, &f, s),
        Some(None) => true,
        None => filter::accepts(host, level, add(pos, side), s),
    }
}

/// `flapFilterEmpty`.
fn flap_filter_empty(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], nbt: &Compound, side: Dir) -> bool {
    match side_filter(nbt, side) {
        Some(f) => f.is_none(),
        None => filter::of(host, level, add(pos, side)).is_none(),
    }
}

fn tunnel_axis(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    level
        .block_property(host, pos, "axis")
        .and_then(|a| Axis::parse(&a))
}

/// The tunnel's open sides (`sides`, its flaps).
pub fn open_sides(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Vec<Dir> {
    let Some(axis) = tunnel_axis(host, level, pos) else {
        return Vec::new();
    };
    let shape = level.block_property(host, pos, "shape").unwrap_or_default();
    super::tunnel::flaps(host, level, pos, axis, &shape)
}

/// `hasDistributionBehaviour`: a side across the belt is open.
pub fn has_distribution(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(axis) = tunnel_axis(host, level, pos) else {
        return false;
    };
    open_sides(host, level, pos).iter().any(|d| d.axis() != axis)
}

/// The belt's speed and movement under the tunnel.
fn belt_below(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<(f32, Dir)> {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let (line, _) = belt::line_of(host, level, below)?;
    let data = crate::kinetics::world::block_data(host, level, line.start)?;
    let speed = crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED);
    Some((speed, belt::movement(line.facing, speed)))
}

/// `BeltTunnelInteractionHandler` for a brass tunnel on the part an item rides into.
pub fn on_belt(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    moving: Dir,
    t: &mut Transported,
    positive: bool,
    current: i32,
) -> super::tunnel::Through {
    use super::tunnel::Through;
    let Some(entity) = host.block_entity(level, pos) else {
        return Through::Pass;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let from = moving.opposite();
    let distribution = has_distribution(&*host, level, pos);
    // `stuckAtTunnel`: `canInsert`.
    let held = stack(&*host, &data).is_some();
    if !flap_accepts(&*host, level, pos, &data, from, &t.stack) || (distribution && held) {
        t.pos = current as f32 + if positive { 0.99 } else { 0.01 };
        return Through::Stuck;
    }
    if !distribution {
        return Through::Pass;
    }
    let mut c = Compound::new();
    set_stack(&*host, &mut c, Some(&t.stack));
    c.insert(ENTERED.into(), Tag::String(dir_name(from).into()));
    c.insert(PROGRESS.into(), crate::kinetics::world::f32_tag(-1.0));
    c.insert(NEW.into(), Tag::Byte(1));
    let _ = entity.merge_data(host, c);
    Through::Taken
}

/// `insertIntoTunnel`: what is left of `s` going out of the tunnel's `side`; None when it can't
/// go that way at all.
fn insert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &Compound,
    side: Dir,
    s: ItemStack,
    simulate: bool,
) -> Option<Option<ItemStack>> {
    if !flap_accepts(&*host, level, pos, nbt, side, &s) {
        return None;
    }
    let (speed, moving) = belt_below(&*host, level, pos)?;
    let below = [pos[0], pos[1] - 1, pos[2]];
    let out = add(below, side);
    match id_at(&*host, level, out).as_str() {
        "create:belt" => {
            let (line, _) = belt::line_of(&*host, level, out)?;
            let data = crate::kinetics::world::block_data(&*host, level, line.start)?;
            let v = crate::kinetics::world::get_f32(&data, crate::kinetics::world::SPEED);
            if !line.slope.carries() || v == 0.0 || belt::movement(line.facing, v) == side.opposite() {
                return None;
            }
            Some(belt::insert_from_side(host, level, out, side, s, 0.0, simulate))
        }
        "create:depot" | "create:item_drain" => {
            if simulate {
                let free = crate::processing::depot::read_slots(&*host, level, out, 1)
                    .and_then(|v| v.into_iter().next())
                    .is_some_and(|h| h.is_none());
                return Some(if free { None } else { Some(s) });
            }
            let n = side.normal();
            Some(crate::logistics::belt::insert_into(
                host,
                &crate::processing::recipes::Book::default(),
                level,
                out,
                n,
                s,
            ))
        }
        _ if side == moving => {
            if crate::fluids::pipes::solid_face(&*host, level, out, opposite_api(side)) {
                return None;
            }
            if !simulate {
                let (line, index) = belt::line_of(&*host, level, below)?;
                let v = belt::chain_speed(line.facing, speed);
                let p = line.point(index as f32 + if v > 0.0 { 1.0 } else { 0.0 });
                let m = v.abs().max(1.0 / 8.0) as f64;
                let n = side.normal();
                let motion = [n[0] as f64 * m, 1.0 / 8.0, n[2] as f64 * m];
                if let Ok(Some(e)) = level.spawn_item(host, p[0], p[1] + 6.0 / 16.0, p[2], s, 10) {
                    let _ = e.set_velocity(host, motion);
                }
            }
            Some(None)
        }
        _ => None,
    }
}

fn opposite_api(d: Dir) -> Direction {
    match d.opposite() {
        Dir::Down => Direction::Down,
        Dir::Up => Direction::Up,
        Dir::North => Direction::North,
        Dir::South => Direction::South,
        Dir::West => Direction::West,
        Dir::East => Direction::East,
    }
}

/// `addValidOutputsOf(this)`: the open sides across the belt first, then along it.
fn outputs(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], speed: f32, moving: Dir) -> Vec<Dir> {
    let open = open_sides(host, level, pos);
    let below = [pos[0], pos[1] - 1, pos[2]];
    let mut out = Vec::new();
    for side_pass in [true, false] {
        for d in [Dir::South, Dir::West, Dir::North, Dir::East] {
            if d == moving && speed == 0.0 {
                continue;
            }
            if side_pass == (d.axis() == moving.axis()) {
                continue;
            }
            if d == moving.opposite() || !open.contains(&d) {
                continue;
            }
            // A pulling belt funnel facing that way takes nothing from a tunnel.
            let o = add(below, d);
            let above = [o[0], o[1] + 1, o[2]];
            if super::funnel::is_belt_funnel(&id_at(host, level, above))
                && level.block_property(host, above, "shape").as_deref() == Some("pulling")
                && level
                    .block_property(host, above, "facing")
                    .and_then(|f| Dir::parse(&f))
                    == Some(d)
            {
                continue;
            }
            let takes = matches!(
                id_at(host, level, o).as_str(),
                "create:belt" | "create:depot" | "create:item_drain"
            );
            if takes || d == moving {
                out.push(d);
            }
        }
    }
    out
}

/// `BrassTunnelBlockEntity.tick`; true when its data changed.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let mut changed = false;
    let mut progress = crate::kinetics::world::get_f32(nbt, PROGRESS) as i32;
    if nbt.get(&PROGRESS.into()).is_none() {
        progress = -1;
    }
    if progress > 0 {
        progress -= 1;
        nbt.insert(PROGRESS.into(), crate::kinetics::world::f32_tag(progress as f32));
        changed = true;
    }
    let Some((speed, moving)) = belt_below(&*host, level, pos) else {
        return changed;
    };
    if speed == 0.0 {
        return changed;
    }
    let Some(held) = stack(&*host, nbt) else {
        return changed;
    };
    let data = nbt.clone();
    // The targets: filtered ones first (`distributionTargets.get(true)`).
    let targets = |host: &mut dyn ServerHost| -> [Vec<Dir>; 2] {
        let mut lists = [Vec::new(), Vec::new()];
        for d in outputs(&*host, level, pos, speed, moving) {
            if insert(host, level, pos, &data, d, held.clone(), true).is_none() {
                continue;
            }
            let filtered = !flap_filter_empty(&*host, level, pos, &data, d);
            lists[if filtered { 0 } else { 1 }].push(d);
        }
        lists
    };
    if progress == -1 {
        let lists = targets(host);
        if lists.iter().all(Vec::is_empty) {
            return changed;
        }
        if get_bool(nbt, NEW) {
            nbt.insert(NEW.into(), Tag::Byte(0));
            nbt.insert(PROGRESS.into(), crate::kinetics::world::f32_tag(2.0));
        } else {
            nbt.insert(PROGRESS.into(), crate::kinetics::world::f32_tag(TIMER as f32));
        }
        return true;
    }
    if progress != 0 {
        return changed;
    }
    let entered = match nbt.get(&ENTERED.into()) {
        Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy().to_lowercase()),
        _ => None,
    };
    let mut rest = Some(held.clone());
    for list in targets(host) {
        let Some(s) = rest.clone() else { break };
        let valid: Vec<Dir> = list.into_iter().filter(|d| Some(*d) != entered).collect();
        rest = distribute(host, level, pos, nbt, &valid, s);
        nbt.insert(PROGRESS.into(), crate::kinetics::world::f32_tag(-1.0));
    }
    set_stack(&*host, nbt, rest.as_ref());
    if rest.is_none() {
        nbt.remove(&ENTERED.into());
    }
    true
}

/// `distribute`: what is left of `s` after handing it to `targets` in the tunnel's mode.
fn distribute(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    targets: &[Dir],
    s: ItemStack,
) -> Option<ItemStack> {
    let n = targets.len();
    if n == 0 {
        return Some(s);
    }
    let mode = get_i32(nbt, MODE);
    let (force, split, robin) = (
        matches!(mode, 1 | 3),
        matches!(mode, 0 | 1 | 6),
        matches!(mode, 2 | 3),
    );
    let previous = get_i32(nbt, PREVIOUS).max(0) as usize;
    let mut start = previous % n;
    if mode == 5 {
        let t = level.game_time(&*host).unwrap_or(0) as usize;
        start = (t.wrapping_mul(2654435761) >> 7) % n;
    }
    if matches!(mode, 4 | 6) {
        start = 0;
    }
    let data = nbt.clone();
    let mut distributed: Vec<(usize, u32)> = Vec::new();
    let mut full: Vec<usize> = Vec::new();
    let mut to_distribute = s.count();
    let one = |count: u32| {
        let mut x = s.clone();
        let _ = x.set_count(count);
        x
    };
    'again: for distribute_again in [true, false] {
        let mut this_cycle = to_distribute;
        let mut remaining = n;
        let mut leftovers = 0;
        for simulate in [true, false] {
            if remaining == 0 {
                break;
            }
            leftovers = 0;
            let mut index = start;
            let size = to_distribute;
            let split_size = size / remaining as u32;
            let mut split_rest = size % remaining as u32;
            let mut visited = 0;
            this_cycle = to_distribute;
            if !(force || split) && simulate {
                continue;
            }
            while visited < n {
                let i = index;
                index = (index + 1) % n;
                visited += 1;
                if full.contains(&i) {
                    if split && simulate {
                        remaining -= 1;
                    }
                    continue;
                }
                let count = if split {
                    split_size + u32::from(split_rest > 0)
                } else {
                    size
                };
                if count == 0 {
                    continue;
                }
                let before = distributed.iter().find(|(j, _)| *j == i).map_or(0, |e| e.1);
                let try_count = count + before;
                let left = insert(host, level, pos, &data, targets[i], one(try_count), true);
                let left_n = |l: &Option<Option<ItemStack>>| match l {
                    None => None,
                    Some(None) => Some(0),
                    Some(Some(x)) => Some(x.count()),
                };
                let ln = left_n(&left);
                let failed = match ln {
                    None => true,
                    Some(c) => c == if before > 0 { count + 1 } else { count },
                };
                if failed {
                    if force {
                        return Some(s);
                    }
                    if split && simulate {
                        remaining -= 1;
                    }
                    if !simulate {
                        full.push(i);
                    }
                    if robin {
                        break;
                    }
                    continue;
                }
                let left_count = ln.unwrap_or(0).min(count);
                if left_count > 0 && !simulate {
                    full.push(i);
                }
                if !simulate {
                    let went = count - left_count;
                    match distributed.iter_mut().find(|(j, _)| *j == i) {
                        Some(e) => e.1 += went,
                        None => distributed.push((i, went)),
                    }
                }
                leftovers += left_count;
                this_cycle = this_cycle.saturating_sub(count);
                if this_cycle == 0 {
                    break;
                }
                split_rest = split_rest.saturating_sub(1);
                if !split {
                    break;
                }
            }
        }
        to_distribute = this_cycle + leftovers;
        if leftovers == 0 && distribute_again {
            break 'again;
        }
        if !split {
            break;
        }
    }
    let mut failed = 0;
    for (i, count) in distributed {
        if count == 0 {
            continue;
        }
        match insert(host, level, pos, &data, targets[i], one(count), false) {
            None => failed += count,
            Some(Some(l)) => failed += l.count(),
            Some(None) => {}
        }
    }
    to_distribute += failed;
    nbt.insert(PREVIOUS.into(), Tag::Int(((previous + 1) % n) as i32));
    (to_distribute > 0).then(|| one(to_distribute))
}
