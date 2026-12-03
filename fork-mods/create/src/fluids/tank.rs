//! Fluid tanks (`FluidTankBlockEntity`) and Create's multiblock rules for them
//! (`ConnectivityHandler`): tanks of one kind join into a square column up to 3 wide and 32 high,
//! 8 buckets a block (`fluidTankCapacity`), its fluid kept by the controller (the north-west
//! bottom corner). A tank placed or left by a broken neighbour looks for the largest structure it
//! can lead (`formMulti`); breaking a part splits its structure (`splitMulti`), handing the
//! fluid to the parts left a block's worth each.

use std::collections::HashMap;

use mod_api::{Compound, FluidStack, Host, LevelRef, ServerHost, Tag};

use super::tanks::{self, BOTH, NbtTanks};
use super::{Pos, get_int, get_pos, pos_tag, same};
use crate::kinetics::world::{bool_tag, get_bool};

pub const PER_BLOCK: u32 = 8000;
pub const MAX_WIDTH: i32 = 3;
pub const MAX_HEIGHT: i32 = 32;

pub const CONTROLLER: &str = "Controller";
pub const WIDTH: &str = "Size";
pub const HEIGHT: &str = "Height";
pub const WINDOW: &str = "Window";
pub const FLUIDS: &str = "Fluids";
pub const UPDATING: &str = "Updating";
pub const INITIALIZED: &str = "Initialized";

/// One tank block as its saved data says.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub pos: Pos,
    pub controller: Pos,
    pub width: i32,
    pub height: i32,
    pub window: bool,
    pub fluid: Option<FluidStack>,
    /// A creative tank's part (only kept for removed parts).
    pub creative: bool,
}

impl Part {
    pub fn is_controller(&self) -> bool {
        self.controller == self.pos
    }
}

pub fn is_tank(id: &str) -> bool {
    matches!(id, "create:fluid_tank" | "create:creative_fluid_tank")
}

fn kind_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<String> {
    level
        .block(host, pos)
        .map(|b| b.id(host))
        .filter(|id| is_tank(id))
}

pub fn read_part(host: &dyn Host, pos: Pos, data: &Compound) -> Part {
    let width = get_int(data, WIDTH).max(1);
    let height = get_int(data, HEIGHT).max(1);
    Part {
        pos,
        controller: get_pos(data, CONTROLLER).unwrap_or(pos),
        width,
        height,
        window: data.get(&WINDOW.into()).is_none() || get_bool(data, WINDOW),
        fluid: tanks::read_from(host, data, FLUIDS, 1).pop().flatten(),
        creative: false,
    }
}

/// The tank at `pos` of kind `kind`.
pub fn part_at(host: &dyn Host, level: LevelRef, pos: Pos, kind: &str) -> Option<Part> {
    if kind_at(host, level, pos).as_deref() != Some(kind) {
        return None;
    }
    let data = host.block_entity(level, pos)?.data(host)?;
    Some(read_part(host, pos, &data))
}

/// The controller's view of the structure `pos` belongs to.
pub fn controller_of(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Part> {
    let kind = kind_at(host, level, pos)?;
    let part = part_at(host, level, pos, &kind)?;
    if part.is_controller() {
        return Some(part);
    }
    part_at(host, level, part.controller, &kind)
}

/// The `FLUIDS` handler of the tank at `pos`: its controller's one tank, a block's capacity per
/// part of the structure.
pub fn handler(
    host: &dyn Host,
    level: LevelRef,
    pos: Pos,
) -> Option<Box<dyn mod_api::ResourceHandler<mod_api::FluidResource>>> {
    let kind = kind_at(host, level, pos)?;
    let c = controller_of(host, level, pos)?;
    if crate::kinetics::world::block_data(host, level, c.pos)
        .as_ref()
        .and_then(super::boiler::data)
        .is_some()
    {
        return Some(Box::new(super::boiler::Intake { level, pos: c.pos }));
    }
    Some(Box::new(NbtTanks {
        level,
        at: c.pos,
        key: FLUIDS,
        capacities: vec![capacity(c.width, c.height)],
        access: vec![BOTH],
        creative: kind == "create:creative_fluid_tank",
    }))
}

pub fn capacity(width: i32, height: i32) -> u32 {
    (width * width * height) as u32 * PER_BLOCK
}

/// Predicts whether a vanilla bucket click will be handled by the tank on the server.
pub fn uses_bucket(host: &dyn Host, level: LevelRef, pos: Pos, bucket: &str) -> bool {
    let Some(part) = controller_of(host, level, pos) else {
        return false;
    };
    if crate::kinetics::world::block_data(host, level, part.pos)
        .as_ref()
        .and_then(super::boiler::data)
        .is_some()
    {
        return bucket == "minecraft:water_bucket";
    }
    if bucket == "minecraft:bucket" {
        return part.fluid.is_some_and(|fluid| {
            fluid.amount >= super::BUCKET
                && super::fluid_id(host, &fluid).is_some_and(|id| host.fluid_bucket(&id).is_some())
        });
    }
    let id = match bucket {
        "minecraft:water_bucket" => "minecraft:water",
        "minecraft:lava_bucket" => "minecraft:lava",
        _ => return false,
    };
    if kind_at(host, level, pos).as_deref() == Some("create:creative_fluid_tank") {
        return true;
    }
    let room = |used| capacity(part.width, part.height).saturating_sub(used) >= super::BUCKET;
    part.fluid.as_ref().map_or_else(
        || room(0),
        |held| room(held.amount) && held.key() == host.fluid_key(id) && !held.has_components(),
    )
}

fn write(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, data: Compound) {
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.merge_data(host, data);
    }
}

fn set_fluid(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fluid: Option<FluidStack>) {
    tanks::write(host, level, pos, FLUIDS, &[fluid]);
}

/// A new tank (`Uninitialized`): it looks for a structure on its first tick.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, nbt: &mut Compound) -> bool {
    let first = !get_bool(nbt, INITIALIZED);
    if first {
        nbt.insert(INITIALIZED.into(), bool_tag(true));
        if nbt.get(&WINDOW.into()).is_none() {
            nbt.insert(WINDOW.into(), bool_tag(true));
        }
    }
    if !first && !get_bool(nbt, UPDATING) {
        return false;
    }
    nbt.insert(UPDATING.into(), bool_tag(false));
    let part = read_part(&*host, pos, nbt);
    if part.is_controller() {
        // Done after this tick's data is stored: the search reads and writes the parts' data.
        PENDING.lock().unwrap().push((level, pos));
    }
    true
}

static PENDING: std::sync::Mutex<Vec<(LevelRef, Pos)>> = std::sync::Mutex::new(Vec::new());

/// The structures queued by this tick's tanks: formed once the level's block entities ticked.
pub fn form_pending(host: &mut dyn ServerHost, level: LevelRef) {
    let queued: Vec<Pos> = {
        let mut p = PENDING.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = p.drain(..).partition(|(l, _)| *l == level);
        *p = rest;
        mine.into_iter().map(|(_, pos)| pos).collect()
    };
    for pos in queued {
        if let Some(kind) = kind_at(&*host, level, pos) {
            form_multi(host, level, pos, &kind);
        }
    }
}

/// `SearchCache`: each position's controller, as the search changes them.
#[derive(Default)]
struct Cache(HashMap<Pos, Option<Part>>);

impl Cache {
    fn get(&mut self, host: &dyn Host, level: LevelRef, pos: Pos, kind: &str) -> Option<Part> {
        if let Some(v) = self.0.get(&pos) {
            return v.clone();
        }
        let part = part_at(host, level, pos, kind);
        let controller = part.and_then(|p| {
            if p.is_controller() {
                Some(p)
            } else {
                part_at(host, level, p.controller, kind)
            }
        });
        self.0.insert(pos, controller.clone());
        controller
    }
}

/// `ConnectivityHandler.formMulti` from the tank at `start`.
pub fn form_multi(host: &mut dyn ServerHost, level: LevelRef, start: Pos, kind: &str) {
    let mut cache = Cache::default();
    let mut frontier = vec![start];
    let mut visited = std::collections::HashSet::new();
    let mut queue: Vec<(u32, Pos)> = Vec::new();
    let min_x = start[0] - MAX_WIDTH;
    let min_z = start[2] - MAX_WIDTH;
    while !frontier.is_empty() {
        let p = frontier.remove(0);
        if !visited.insert(p) {
            continue;
        }
        let amount = try_form(host, level, p, kind, &mut cache, true);
        if amount > 1 {
            queue.push((amount, p));
        }
        for next in [
            [p[0] - 1, p[1], p[2]],
            [p[0], p[1] - 1, p[2]],
            [p[0], p[1], p[2] - 1],
        ] {
            if next[0] <= min_x || next[2] <= min_z || visited.contains(&next) {
                continue;
            }
            if part_at(&*host, level, next, kind).is_some() {
                frontier.push(next);
            }
        }
    }
    // A priority queue, largest first; ties as Java's heap gives them, by insertion here.
    queue.sort_by_key(|q| std::cmp::Reverse(q.0));
    visited.clear();
    for (_, p) in queue {
        if visited.insert(p) {
            try_form(host, level, p, kind, &mut cache, false);
        }
    }
}

/// `tryToFormNewMulti`: the largest structure the controller at `pos` can lead, by width.
fn try_form(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    kind: &str,
    cache: &mut Cache,
    simulate: bool,
) -> u32 {
    let Some(me) = part_at(&*host, level, pos, kind) else {
        return 0;
    };
    if !me.is_controller() {
        return 0;
    }
    let mut best_width = 1;
    let mut best_amount: i64 = -1;
    for w in 1..=MAX_WIDTH {
        let amount = try_form_of_width(host, level, &me, w, kind, cache, true) as i64;
        if amount < best_amount {
            continue;
        }
        best_width = w;
        best_amount = amount;
    }
    let best_amount = best_amount.max(0) as u32;
    if !simulate {
        if me.width == best_width && (me.width * me.width * me.height) as u32 == best_amount {
            return best_amount;
        }
        split(host, level, pos, kind, Some(cache), None);
        let me = part_at(&*host, level, pos, kind).unwrap_or(me);
        try_form_of_width(host, level, &me, best_width, kind, cache, false);
        let height = best_amount as i32 / best_width / best_width;
        let mut data = Compound::new();
        data.insert(WIDTH.into(), Tag::Int(best_width));
        data.insert(HEIGHT.into(), Tag::Int(height));
        write(host, level, pos, data);
        // `setTankSize`: what overflows the new size is lost.
        if let Some(f) = part_at(&*host, level, pos, kind).and_then(|p| p.fluid) {
            let cap = capacity(best_width, height);
            if f.amount > cap {
                set_fluid(host, level, pos, Some(f.with_amount(cap)));
            }
        }
        notify_updated(host, level, pos, kind);
    }
    best_amount
}

fn offset_y(origin: Pos, x: i32, y: i32, z: i32) -> Pos {
    [origin[0] + x, origin[1] + y, origin[2] + z]
}

/// `tryToFormNewMultiOfWidth`.
fn try_form_of_width(
    host: &mut dyn ServerHost,
    level: LevelRef,
    me: &Part,
    width: i32,
    kind: &str,
    cache: &mut Cache,
    simulate: bool,
) -> u32 {
    let origin = me.pos;
    let fluid = me.fluid.clone();
    let mut amount = 0;
    let mut height = 0;
    'search: for y in 0..MAX_HEIGHT {
        for x in 0..width {
            for z in 0..width {
                let p = offset_y(origin, x, y, z);
                let Some(controller) = cache.get(&*host, level, p, kind) else {
                    break 'search;
                };
                let other = controller.width;
                if other > width {
                    break 'search;
                }
                if other == width && controller.height == MAX_HEIGHT {
                    break 'search;
                }
                let c = controller.pos;
                if c != origin
                    && (c[0] < origin[0]
                        || c[2] < origin[2]
                        || c[0] + other > origin[0] + width
                        || c[2] + other > origin[2] + width)
                {
                    break 'search;
                }
                if let (Some(a), Some(b)) = (&fluid, &controller.fluid)
                    && !same(a, b)
                {
                    break 'search;
                }
            }
        }
        amount += (width * width) as u32;
        height += 1;
    }
    if simulate {
        return amount;
    }
    let mut gathered = fluid;
    let creative = kind == "create:creative_fluid_tank";
    for y in 0..height {
        for x in 0..width {
            for z in 0..width {
                let p = offset_y(origin, x, y, z);
                if p == origin {
                    continue;
                }
                let Some(part) = part_at(&*host, level, p, kind) else {
                    continue;
                };
                if let Some(f) = part.fluid.clone() {
                    match &mut gathered {
                        Some(g) if !creative => g.amount += f.amount,
                        Some(_) => {}
                        None => gathered = Some(f),
                    }
                    set_fluid(host, level, p, None);
                }
                split(host, level, p, kind, Some(cache), None);
                let mut data = Compound::new();
                data.insert(CONTROLLER.into(), pos_tag(origin));
                data.insert(WIDTH.into(), Tag::Int(width));
                data.insert(HEIGHT.into(), Tag::Int(height));
                data.insert(UPDATING.into(), bool_tag(false));
                write(host, level, p, data);
                cache.0.insert(
                    p,
                    Some(Part {
                        width,
                        height,
                        ..me.clone()
                    }),
                );
                notify_part(host, level, p, origin, height, kind);
            }
        }
    }
    if gathered != me.fluid {
        set_fluid(host, level, origin, gathered);
    }
    amount
}

/// `splitMultiAndInvalidate` of the structure `pos` belongs to. `removed` is the controller's
/// data when it is the block being removed (its entity is gone): all of its fluid is handed out.
fn split(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    kind: &str,
    mut cache: Option<&mut Cache>,
    removed: Option<Part>,
) {
    let controller = match &removed {
        Some(r) if r.is_controller() => Some(r.clone()),
        _ => {
            let Some(part) = part_at(&*host, level, pos, kind) else {
                return;
            };
            if part.is_controller() {
                Some(part)
            } else {
                part_at(&*host, level, part.controller, kind)
            }
        }
    };
    let Some(c) = controller else { return };
    if c.width == 1 && c.height == 1 {
        return;
    }
    let origin = c.pos;
    let gone = removed.as_ref().is_some_and(|r| r.pos == origin);
    let creative = kind == "create:creative_fluid_tank";
    let mut to_give = c.fluid.clone();
    if let Some(f) = &mut to_give
        && !gone
        && !creative
    {
        f.amount = f.amount.saturating_sub(PER_BLOCK);
    }
    // The controller keeps a block's worth (`setTankSize(0, 1)`).
    if !gone && let Some(f) = c.fluid.clone() {
        set_fluid(
            host,
            level,
            origin,
            Some(f.with_amount(f.amount.min(PER_BLOCK))),
        );
    }
    for y in 0..c.height {
        for x in 0..c.width {
            for z in 0..c.width {
                let p = offset_y(origin, x, y, z);
                let Some(part) = part_at(&*host, level, p, kind) else {
                    continue;
                };
                if part.controller != origin {
                    continue;
                }
                // `removeController(true)`.
                let mut data = Compound::new();
                data.insert(CONTROLLER.into(), pos_tag(p));
                data.insert(WIDTH.into(), Tag::Int(1));
                data.insert(HEIGHT.into(), Tag::Int(1));
                data.insert(UPDATING.into(), bool_tag(true));
                data.insert(WINDOW.into(), bool_tag(c.window));
                write(host, level, p, data);
                for (k, v) in [("bottom", "true"), ("top", "true")] {
                    crate::kinetics::world::set_property(host, level, p, k, v);
                }
                let shape = if c.window { "window" } else { "plain" };
                crate::kinetics::world::set_property(host, level, p, "shape", shape);
                if p != origin
                    && let Some(f) = &mut to_give
                    && f.amount > 0
                {
                    if creative {
                        if part.fluid.is_none() {
                            set_fluid(host, level, p, Some(f.clone()));
                        }
                    } else {
                        let share = f.amount.min(PER_BLOCK);
                        f.amount -= share;
                        set_fluid(host, level, p, Some(f.with_amount(share)));
                    }
                }
                if let Some(cache) = cache.as_deref_mut() {
                    cache.0.insert(p, part_at(&*host, level, p, kind));
                }
            }
        }
    }
}

/// `notifyMultiUpdated` of a part: its `top` and `bottom`.
fn notify_part(
    host: &mut dyn ServerHost,
    level: LevelRef,
    p: Pos,
    origin: Pos,
    height: i32,
    _kind: &str,
) {
    let bottom = if origin[1] == p[1] { "true" } else { "false" };
    let top = if origin[1] + height - 1 == p[1] {
        "true"
    } else {
        "false"
    };
    crate::kinetics::world::set_property(host, level, p, "bottom", bottom);
    crate::kinetics::world::set_property(host, level, p, "top", top);
}

/// `notifyMultiUpdated` of the controller: its own `top` and `bottom`, then every part's window
/// (`setWindows`).
fn notify_updated(host: &mut dyn ServerHost, level: LevelRef, origin: Pos, kind: &str) {
    let Some(c) = part_at(&*host, level, origin, kind) else {
        return;
    };
    notify_part(host, level, origin, origin, c.height, kind);
    set_windows(host, level, &c, c.window);
}

/// `setWindows`: one block wide, every part has a window; two wide, a corner window each; three
/// wide, the middles of the sides.
pub fn set_windows(host: &mut dyn ServerHost, level: LevelRef, c: &Part, window: bool) {
    let mut data = Compound::new();
    data.insert(WINDOW.into(), bool_tag(window));
    write(host, level, c.pos, data);
    for y in 0..c.height {
        for x in 0..c.width {
            for z in 0..c.width {
                let p = offset_y(c.pos, x, y, z);
                let shape = if !window {
                    "plain"
                } else {
                    match c.width {
                        1 => "window",
                        2 => match (x, z) {
                            (0, 0) => "window_nw",
                            (0, _) => "window_sw",
                            (_, 0) => "window_ne",
                            _ => "window_se",
                        },
                        3 if (x - z).abs() == 1 => "window",
                        _ => "plain",
                    }
                };
                crate::kinetics::world::set_property(host, level, p, "shape", shape);
            }
        }
    }
}

/// A tank part was removed (`FluidTankBlock.onRemove`): its structure splits, its parts look
/// again on their next tick. `removed` is what its data said just before.
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, removed: Part, kind: &str) {
    if removed.is_controller() {
        split(host, level, removed.pos, kind, None, Some(removed));
        return;
    }
    split(host, level, removed.controller, kind, None, None);
}

/// The fill height of a structure, 0 to 1, and its fluid: what `FluidTankRenderer` draws.
pub fn fill_state(c: &Part) -> f32 {
    let cap = capacity(c.width, c.height);
    c.fluid
        .as_ref()
        .map_or(0.0, |f| f.amount as f32 / cap as f32)
}
