//! Item vaults (`ItemVaultBlockEntity`): blocks of one horizontal axis join into a structure up
//! to 3 wide and three times its width long (`ConnectivityHandler` along x or z), each block
//! holding 20 stacks (`vaultCapacity`). The structure answers the game's `ITEMS` capability as
//! one inventory, every part's slots in Create's order (`SameSizeCombinedInvWrapper`), so a
//! hopper or funnel on any face reaches all of it.

use std::collections::{HashMap, HashSet};

use mod_api::{
    Compound, Host, ItemResource, ItemStack, LevelRef, ModContainer, ResourceHandler, ServerHost,
    Tag, Transaction,
};

use crate::fluids::{Pos, get_int, get_pos, pos_tag};
use crate::kinetics::world::{bool_tag, get_bool};

pub const SLOTS: usize = 20;
pub const MAX_WIDTH: i32 = 3;
pub const CONTROLLER: &str = "Controller";
pub const WIDTH: &str = "Size";
pub const LENGTH: &str = "Length";
pub const UPDATING: &str = "Updating";
pub const INITIALIZED: &str = "Initialized";

pub fn container() -> ModContainer {
    let all: Vec<usize> = (0..SLOTS).collect();
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: None,
    }
}

/// `getMaxLength`: three times the width.
pub fn max_length(width: i32) -> i32 {
    width * 3
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub pos: Pos,
    pub controller: Pos,
    pub width: i32,
    pub length: i32,
    /// True along z, false along x.
    pub along_z: bool,
}

impl Part {
    fn is_controller(&self) -> bool {
        self.controller == self.pos
    }
}

fn axis_z(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<bool> {
    if level.block(host, pos)?.id(host) != "create:item_vault" {
        return None;
    }
    Some(level.block_property(host, pos, "axis").as_deref() == Some("z"))
}

pub fn part_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Part> {
    let along_z = axis_z(host, level, pos)?;
    let data = host.block_entity(level, pos)?.data(host)?;
    Some(Part {
        pos,
        controller: get_pos(&data, CONTROLLER).unwrap_or(pos),
        width: get_int(&data, WIDTH).max(1),
        length: get_int(&data, LENGTH).max(1),
        along_z,
    })
}

fn controller_of(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Part> {
    let p = part_at(host, level, pos)?;
    if p.is_controller() {
        Some(p)
    } else {
        part_at(host, level, p.controller)
    }
}

/// The position `length` along and (`a`, `b`) across a structure from `origin`.
fn at(origin: Pos, along_z: bool, length: i32, a: i32, b: i32) -> Pos {
    if along_z {
        [origin[0] + a, origin[1] + b, origin[2] + length]
    } else {
        [origin[0] + length, origin[1] + a, origin[2] + b]
    }
}

/// Every part of the structure the vault at `pos` is in, in Create's slot order.
pub fn parts(host: &dyn Host, level: LevelRef, pos: Pos) -> Vec<Pos> {
    let Some(c) = controller_of(host, level, pos) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for l in 0..c.length {
        for a in 0..c.width {
            for b in 0..c.width {
                out.push(at(c.pos, c.along_z, l, a, b));
            }
        }
    }
    out
}

fn write(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, data: Compound) {
    if let Some(e) = host.block_entity(level, pos) {
        let _ = e.merge_data(host, data);
    }
}

/// A new vault looks for a structure on its first tick; a part let go of looks again.
pub fn tick(nbt: &mut Compound, level: LevelRef, pos: Pos) -> bool {
    let first = !get_bool(nbt, INITIALIZED);
    if first {
        nbt.insert(INITIALIZED.into(), bool_tag(true));
    }
    if !first && !get_bool(nbt, UPDATING) {
        return false;
    }
    nbt.insert(UPDATING.into(), bool_tag(false));
    if get_pos(nbt, CONTROLLER).is_none_or(|c| c == pos) {
        PENDING.lock().unwrap().push((level, pos));
    }
    true
}

static PENDING: std::sync::Mutex<Vec<(LevelRef, Pos)>> = std::sync::Mutex::new(Vec::new());

pub fn form_pending(host: &mut dyn ServerHost, level: LevelRef) {
    let queued: Vec<Pos> = {
        let mut p = PENDING.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = p.drain(..).partition(|(l, _)| *l == level);
        *p = rest;
        mine.into_iter().map(|(_, pos)| pos).collect()
    };
    for pos in queued {
        if part_at(&*host, level, pos).is_some() {
            form_multi(host, level, pos);
        }
    }
}

#[derive(Default)]
struct Cache(HashMap<Pos, Option<Part>>);

impl Cache {
    fn get(&mut self, host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Part> {
        if let Some(v) = self.0.get(&pos) {
            return v.clone();
        }
        let c = controller_of(host, level, pos);
        self.0.insert(pos, c.clone());
        c
    }
}

/// `ConnectivityHandler.formMulti` for a horizontal structure.
fn form_multi(host: &mut dyn ServerHost, level: LevelRef, start: Pos) {
    let mut cache = Cache::default();
    let mut frontier = vec![start];
    let mut visited = HashSet::new();
    let mut queue: Vec<(u32, Pos)> = Vec::new();
    let min_y = start[1] - MAX_WIDTH;
    while !frontier.is_empty() {
        let p = frontier.remove(0);
        if !visited.insert(p) {
            continue;
        }
        let amount = try_form(host, level, p, &mut cache, true);
        if amount > 1 {
            queue.push((amount, p));
        }
        for next in [
            [p[0] - 1, p[1], p[2]],
            [p[0], p[1] - 1, p[2]],
            [p[0], p[1], p[2] - 1],
        ] {
            if next[1] <= min_y || visited.contains(&next) {
                continue;
            }
            if part_at(&*host, level, next).is_some() {
                frontier.push(next);
            }
        }
    }
    queue.sort_by_key(|q| std::cmp::Reverse(q.0));
    visited.clear();
    for (_, p) in queue {
        if visited.insert(p) {
            try_form(host, level, p, &mut cache, false);
        }
    }
}

fn try_form(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    cache: &mut Cache,
    simulate: bool,
) -> u32 {
    let Some(me) = part_at(&*host, level, pos) else {
        return 0;
    };
    if !me.is_controller() {
        return 0;
    }
    let mut best_width = 1;
    let mut best: i64 = -1;
    for w in 1..=MAX_WIDTH {
        let amount = try_width(host, level, &me, w, cache, true) as i64;
        if amount < best {
            continue;
        }
        best_width = w;
        best = amount;
    }
    let best = best.max(0) as u32;
    if !simulate {
        if me.width == best_width && (me.width * me.width * me.length) as u32 == best {
            return best;
        }
        split(host, level, pos, Some(cache));
        try_width(host, level, &me, best_width, cache, false);
        let length = best as i32 / best_width / best_width;
        let mut data = Compound::new();
        data.insert(WIDTH.into(), Tag::Int(best_width));
        data.insert(LENGTH.into(), Tag::Int(length));
        write(host, level, pos, data);
        let large = if best_width > 2 { "true" } else { "false" };
        crate::kinetics::world::set_property(host, level, pos, "large", large);
    }
    best
}

fn try_width(
    host: &mut dyn ServerHost,
    level: LevelRef,
    me: &Part,
    width: i32,
    cache: &mut Cache,
    simulate: bool,
) -> u32 {
    let origin = me.pos;
    let mut amount = 0;
    let mut length = 0;
    'search: for l in 0..max_length(width) {
        for a in 0..width {
            for b in 0..width {
                let p = at(origin, me.along_z, l, a, b);
                let Some(c) = cache.get(&*host, level, p) else {
                    break 'search;
                };
                if c.width > width || (c.width == width && c.length == max_length(width)) {
                    break 'search;
                }
                if c.along_z != me.along_z {
                    break 'search;
                }
                let cp = c.pos;
                if cp != origin {
                    let w = c.width;
                    let bad = (me.along_z && cp[0] < origin[0])
                        || cp[1] < origin[1]
                        || (!me.along_z && cp[2] < origin[2])
                        || (me.along_z && cp[0] + w > origin[0] + width)
                        || cp[1] + w > origin[1] + width
                        || (!me.along_z && cp[2] + w > origin[2] + width);
                    if bad {
                        break 'search;
                    }
                }
            }
        }
        amount += (width * width) as u32;
        length += 1;
    }
    if simulate {
        return amount;
    }
    for l in 0..length {
        for a in 0..width {
            for b in 0..width {
                let p = at(origin, me.along_z, l, a, b);
                if p == origin || part_at(&*host, level, p).is_none() {
                    continue;
                }
                split(host, level, p, Some(cache));
                let mut data = Compound::new();
                data.insert(CONTROLLER.into(), pos_tag(origin));
                data.insert(WIDTH.into(), Tag::Int(width));
                data.insert(LENGTH.into(), Tag::Int(length));
                data.insert(UPDATING.into(), bool_tag(false));
                write(host, level, p, data);
                let large = if width > 2 { "true" } else { "false" };
                crate::kinetics::world::set_property(host, level, p, "large", large);
                cache.0.insert(
                    p,
                    Some(Part {
                        width,
                        length,
                        ..me.clone()
                    }),
                );
            }
        }
    }
    amount
}

/// `splitMultiAndInvalidate`: the parts of the structure `pos` is in lead themselves again and
/// look for a structure on their next tick.
fn split(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, mut cache: Option<&mut Cache>) {
    let Some(c) = controller_of(&*host, level, pos) else {
        return;
    };
    split_from(host, level, &c, &mut cache);
}

fn split_from(
    host: &mut dyn ServerHost,
    level: LevelRef,
    c: &Part,
    cache: &mut Option<&mut Cache>,
) {
    if c.width == 1 && c.length == 1 {
        return;
    }
    for l in 0..c.length {
        for a in 0..c.width {
            for b in 0..c.width {
                let p = at(c.pos, c.along_z, l, a, b);
                let Some(part) = part_at(&*host, level, p) else {
                    continue;
                };
                if part.controller != c.pos {
                    continue;
                }
                let mut data = Compound::new();
                data.insert(CONTROLLER.into(), pos_tag(p));
                data.insert(WIDTH.into(), Tag::Int(1));
                data.insert(LENGTH.into(), Tag::Int(1));
                data.insert(UPDATING.into(), bool_tag(true));
                write(host, level, p, data);
                crate::kinetics::world::set_property(host, level, p, "large", "false");
                if let Some(cache) = cache.as_deref_mut() {
                    cache.0.insert(p, part_at(&*host, level, p));
                }
            }
        }
    }
}

/// A vault part was removed: what its data said, its structure split.
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, removed: Part) {
    if removed.is_controller() {
        split_from(host, level, &removed, &mut None);
    } else {
        split(host, level, removed.controller, None);
    }
}

pub fn removed_part(pos: Pos, nbt: &Compound, along_z: bool) -> Part {
    Part {
        pos,
        controller: get_pos(nbt, CONTROLLER).unwrap_or(pos),
        width: get_int(nbt, WIDTH).max(1),
        length: get_int(nbt, LENGTH).max(1),
        along_z,
    }
}

/// The structure's slots as one handler.
pub struct VaultItems {
    pub level: LevelRef,
    pub parts: Vec<Pos>,
}

impl VaultItems {
    fn slot(&self, host: &dyn Host, index: usize) -> Option<ItemStack> {
        let pos = *self.parts.get(index / SLOTS)?;
        host.block_entity(self.level, pos)?
            .item_slot(host, (index % SLOTS) as u32)
            .ok()
            .flatten()
    }
    fn set(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        stack: Option<ItemStack>,
    ) -> bool {
        let Some(pos) = self.parts.get(index / SLOTS) else {
            return false;
        };
        let Some(e) = host.block_entity(self.level, *pos) else {
            return false;
        };
        e.set_item_slot(host, tx, (index % SLOTS) as u32, stack)
            .is_ok()
    }
}

impl ResourceHandler<ItemResource> for VaultItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.parts.len() * SLOTS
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
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let cap = self.capacity(host, index, resource);
        let have = self.slot(&*host, index);
        let (count, went) = match &have {
            None => (0, amount.min(cap)),
            Some(s) if resource.matches(s) => {
                (s.count(), amount.min(cap.saturating_sub(s.count())))
            }
            Some(_) => return 0,
        };
        if went == 0 {
            return 0;
        }
        let Some(stack) = resource.to_stack(count + went) else {
            return 0;
        };
        if self.set(host, tx, index, Some(stack)) {
            went
        } else {
            0
        }
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(have) = self.slot(&*host, index) else {
            return 0;
        };
        if !resource.matches(&have) {
            return 0;
        }
        let took = amount.min(have.count());
        let rest = (have.count() > took)
            .then(|| resource.to_stack(have.count() - took))
            .flatten();
        if self.set(host, tx, index, rest) {
            took
        } else {
            0
        }
    }
}
