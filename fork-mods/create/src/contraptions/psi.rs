//! Portable storage interfaces (`PortableStorageInterfaceBlockEntity`,
//! `PortableItemInterfaceBlockEntity`, `PortableStorageInterfaceMovement`).
//!
//! A moving interface reaching a standing one that faces it (1.85 blocks ahead of it, within
//! two blocks, not powered) connects them: the standing interface's item handler is then every
//! inventory the contraption carries (`getAllItems`), for hoppers, funnels and chutes beside
//! it. The contraption stalls as it passes the closest point and waits there until nothing has
//! gone through for `psiTimeout` (60) ticks. Block entity keys as Create's: `Timer`, `Distance`,
//! `Powered`; the port keeps the contraption in `HorizonLink` and the moving side's keep-alive
//! in `HorizonKeepAlive`.

use mod_api::{
    Compound, ItemResource, LevelRef, MovingStructureId, ResourceHandler, ServerHost, Tag,
    Transaction,
};

use super::storage::ContraptionItems;
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::{bool_tag, f32_tag, get_bool, get_f32, get_i32};

pub const TIMER: &str = "Timer";
pub const DISTANCE: &str = "Distance";
pub const POWERED: &str = "Powered";
const LINK: &str = "HorizonLink";
const KEEP_ALIVE: &str = "HorizonKeepAlive";

/// `ANIMATION`, `psiTimeout`.
pub const ANIMATION: i32 = 4;
pub const TIMEOUT: i32 = 60;

pub const BLOCK: &str = "create:portable_storage_interface";

/// `isConnected`.
pub fn connected(timer: i32) -> bool {
    (ANIMATION..=TIMEOUT + ANIMATION).contains(&timer)
}

/// `getExtensionDistance` without the client's smoothing: how far the top is out.
pub fn extension(nbt: &Compound) -> f32 {
    let timer = get_i32(nbt, TIMER);
    let progress = if connected(timer) {
        1.0
    } else if timer >= TIMEOUT + ANIMATION {
        1.0 - (timer - TIMEOUT - ANIMATION) as f32 / ANIMATION as f32
    } else {
        timer as f32 / ANIMATION as f32
    };
    progress * progress * get_f32(nbt, DISTANCE) / 2.0
}

pub(crate) fn link(nbt: &Compound) -> Option<MovingStructureId> {
    match nbt.get(&LINK.into()) {
        Some(Tag::Long(v)) if *v > 0 => Some(MovingStructureId::from_raw(*v as u64)),
        _ => None,
    }
}

/// One tick of a standing interface; true when clients should hear of it.
pub fn tick(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> (bool, bool) {
    let mut changed = false;
    let mut sync = false;
    if nbt.get(&TIMER.into()).is_none() {
        nbt.insert(TIMER.into(), Tag::Int(0));
        nbt.insert(DISTANCE.into(), f32_tag(0.0));
        changed = true;
    }
    let powered = level.has_neighbor_signal(host, pos);
    if powered != get_bool(nbt, POWERED) {
        nbt.insert(POWERED.into(), bool_tag(powered));
        changed = true;
        sync = true;
        if powered {
            nbt.remove(&LINK.into());
        }
    }
    let was = connected(get_i32(nbt, TIMER));
    let mut keep = get_i32(nbt, KEEP_ALIVE);
    if keep > 0 {
        keep -= 1;
        nbt.insert(KEEP_ALIVE.into(), Tag::Int(keep));
        changed = true;
        if keep == 0 {
            nbt.remove(&LINK.into());
            nbt.insert(TIMER.into(), Tag::Int(ANIMATION - 1));
            return (true, true);
        }
    }
    let mut timer = get_i32(nbt, TIMER).min(ANIMATION * 2 + TIMEOUT);
    if timer > ANIMATION || timer > 0 && keep == 0 {
        timer -= 1;
        changed = true;
        if timer < ANIMATION {
            sync = true;
        }
        if timer <= 0 || powered {
            nbt.remove(&LINK.into());
        }
    }
    nbt.insert(TIMER.into(), Tag::Int(timer));
    if was != connected(timer) {
        sync = true;
    }
    (changed, sync)
}

/// `startTransferringTo`: a moving interface of structure `sid` reached the one at `pos`.
fn start(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sid: MovingStructureId, distance: f32) {
    let Some(e) = host.block_entity(level, pos) else {
        return;
    };
    let nbt = e.data(&*host).unwrap_or_default();
    if link(&nbt) == Some(sid) {
        return;
    }
    let mut w = Compound::new();
    w.insert(DISTANCE.into(), f32_tag(distance.min(2.0)));
    w.insert(LINK.into(), Tag::Long(sid.raw() as i64));
    // `startConnecting`.
    w.insert(TIMER.into(), Tag::Int(6 + ANIMATION * 2));
    let _ = e.merge_data(host, w);
    crate::contraptions::psi::changed(level, pos);
}

/// Standing interfaces whose data clients should hear about.
static CHANGED: std::sync::Mutex<Vec<(String, [i32; 3])>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn changed(level: LevelRef, pos: [i32; 3]) {
    CHANGED.lock().unwrap().push((level.dimension_id().to_owned(), pos));
}

pub fn take_changed() -> Vec<(String, [i32; 3])> {
    std::mem::take(&mut *CHANGED.lock().unwrap())
}

/// The standing interface of kind `block` at `pos` that faces `facing`'s opposite and isn't
/// powered (`findStationaryInterface`: the same block as the moving one).
fn stationary(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], facing: Dir, block: &str) -> Option<Compound> {
    if super::id_at(host, level, pos) != block {
        return None;
    }
    let f = level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f))?;
    if f != facing.opposite() {
        return None;
    }
    let nbt = host.block_entity(level, pos)?.data(host)?;
    (!get_bool(&nbt, POWERED)).then_some(nbt)
}

/// `getCurrentFacingIfValid`: the moving interface's facing turned with the structure, when
/// it points along a direction.
pub fn current_facing(facing: Dir, rotation: [f64; 4]) -> Option<Dir> {
    let n = facing.normal().map(|v| v as f64);
    let w = mod_api::quaternion_rotate(rotation, n);
    let best = Dir::ALL.into_iter().max_by(|a, b| {
        let dot = |d: &Dir| {
            let v = d.normal();
            v[0] as f64 * w[0] + v[1] as f64 * w[1] + v[2] as f64 * w[2]
        };
        dot(a).total_cmp(&dot(b))
    })?;
    let v = best.normal();
    let d2: f64 = (0..3).map(|i| (w[i] - v[i] as f64).powi(2)).sum();
    (d2.sqrt() <= 0.5).then_some(best)
}

/// `visitNewPosition`: looks for a standing interface at `pos` or one further; the working
/// position kept in `data`.
#[allow(clippy::too_many_arguments)]
pub fn visit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    sid: MovingStructureId,
    facing: Dir,
    rotation: [f64; 4],
    position: [f64; 3],
    pos: [i32; 3],
    data: &mut Compound,
) {
    visit_block(host, BLOCK, level, sid, facing, rotation, position, pos, data);
}

/// `visit` for an interface of kind `block` (the fluid interface as well).
#[allow(clippy::too_many_arguments)]
pub fn visit_block(
    host: &mut dyn ServerHost,
    block: &str,
    level: LevelRef,
    sid: MovingStructureId,
    facing: Dir,
    rotation: [f64; 4],
    position: [f64; 3],
    pos: [i32; 3],
    data: &mut Compound,
) {
    let Some(current) = current_facing(facing, rotation) else {
        data.remove(&"WorkingPos".into());
        return;
    };
    let found = (0..2)
        .map(|i| super::add(pos, current, i))
        .find(|p| stationary(&*host, level, *p, current, block).is_some());
    let Some(p) = found else {
        data.remove(&"WorkingPos".into());
        return;
    };
    data.insert("WorkingPos".into(), Tag::IntArray(p.to_vec().into()));
    let n = current.normal();
    let diff: f64 = (0..3)
        .map(|i| (p[i] as f64 + 0.5 - position[i]) * n[i] as f64)
        .sum();
    start(host, level, p, sid, (diff.abs() + 1.85 - 1.0) as f32);
}

/// `tick`: holds the contraption at the interface until it has been idle; the new `stall`.
#[allow(clippy::too_many_arguments)]
pub fn tick_actor(
    host: &mut dyn ServerHost,
    level: LevelRef,
    sid: MovingStructureId,
    facing: Dir,
    rotation: [f64; 4],
    position: [f64; 3],
    motion: [f64; 3],
    data: &mut Compound,
    stall: bool,
) -> bool {
    tick_actor_block(host, BLOCK, level, sid, facing, rotation, position, motion, data, stall)
}

/// `tick_actor` for an interface of kind `block`.
#[allow(clippy::too_many_arguments)]
pub fn tick_actor_block(
    host: &mut dyn ServerHost,
    block: &str,
    level: LevelRef,
    sid: MovingStructureId,
    facing: Dir,
    rotation: [f64; 4],
    position: [f64; 3],
    motion: [f64; 3],
    data: &mut Compound,
    stall: bool,
) -> bool {
    let p = match data.get(&"WorkingPos".into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => return false,
    };
    let target = p.map(|v| v as f64 + 0.5);
    let dist = |a: [f64; 3]| (0..3).map(|i| (a[i] - target[i]).powi(2)).sum::<f64>().sqrt();
    let next = [position[0] + motion[0], position[1] + motion[1], position[2] + motion[2]];
    let mut stall = stall || dist(position) < dist(next);
    let reset = |data: &mut Compound| {
        data.remove(&"WorkingPos".into());
        false
    };
    let Some(current) = current_facing(facing, rotation) else {
        return reset(data);
    };
    let Some(nbt) = stationary(&*host, level, p, current, block) else {
        return reset(data);
    };
    if link(&nbt).is_none() {
        start(host, level, p, sid, get_f32(&nbt, DISTANCE));
    }
    let timer = host
        .block_entity(level, p)
        .and_then(|e| e.data(&*host))
        .map_or(0, |n| get_i32(&n, TIMER));
    if let Some(e) = host.block_entity(level, p) {
        let mut w = Compound::new();
        w.insert(KEEP_ALIVE.into(), Tag::Int(2));
        let _ = e.merge_data(host, w);
    }
    if stall && timer <= ANIMATION {
        stall = false;
    }
    stall
}

/// The standing interface's item handler while connected.
pub struct PsiItems {
    level: LevelRef,
    pos: [i32; 3],
    inner: ContraptionItems,
}

/// The handler of the interface at `pos`, if it is connected to a contraption now.
pub fn handler(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<PsiItems> {
    let nbt = host.block_entity(level, pos)?.data(host)?;
    let sid = link(&nbt)?;
    if !connected(get_i32(&nbt, TIMER)) {
        return None;
    }
    let info = host.structure_info(sid)?;
    Some(PsiItems {
        level,
        pos,
        inner: ContraptionItems::of(host, &info),
    })
}

impl PsiItems {
    /// `onContentTransferred`.
    fn transferred(&self, host: &mut dyn ServerHost) {
        if let Some(e) = host.block_entity(self.level, self.pos) {
            let mut w = Compound::new();
            w.insert(TIMER.into(), Tag::Int(TIMEOUT + ANIMATION));
            let _ = e.merge_data(host, w);
            changed(self.level, self.pos);
        }
    }
}

impl ResourceHandler<ItemResource> for PsiItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner.size(host)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.inner.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        self.inner.capacity(host, index, resource)
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let went = self.inner.insert(host, tx, index, resource, amount);
        if went > 0 {
            self.transferred(host);
        }
        went
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let took = self.inner.extract(host, tx, index, resource, amount);
        if took > 0 {
            self.transferred(host);
        }
        took
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_comes_out_then_stays_until_the_timer_runs_down() {
        let mut nbt = Compound::new();
        nbt.insert(DISTANCE.into(), f32_tag(2.0));
        let at = |t: i32, n: &mut Compound| {
            n.insert(TIMER.into(), Tag::Int(t));
            extension(n)
        };
        assert_eq!(at(14, &mut nbt), 1.0);
        assert_eq!(at(2, &mut nbt), 0.25);
        assert_eq!(at(0, &mut nbt), 0.0);
        assert!(!connected(3) && connected(4) && connected(64) && !connected(65));
    }
}
