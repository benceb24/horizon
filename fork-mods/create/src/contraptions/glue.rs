//! Super glue (`SuperGlueEntity`, `SuperGlueSelectionPacket`, `SuperGlueRemovalPacket`,
//! `SuperGlueHandler`, `SuperGlueSelectionHelper`): a box of blocks that move together. Create
//! keeps each glued area as an entity; the port keeps them per level in the world's mod data
//! (`horizon-mod-data/create/glue.txt`). The client chooses the box (`glue_view`, Create's
//! `SuperGlueSelectionHandler`) and sends its corners; the server checks the selection again,
//! wears the glue and adds the area. A contraption takes the areas holding any block it carries
//! and puts them back moved and turned with its blocks.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{Compound, DisassemblyReport, Hand, Host, LevelRef, PlayerRef, ServerHost, Tag};

use super::{attached_towards, id_at, movement_necessary, not_supportive};
use crate::kinetics::geometry::Dir;

/// `SuperGlueSelectionHandler`: the second corner must be closer than this to the first.
pub const MAX_SPAN: f64 = 24.0;
/// `SuperGlueSelectionPacket.handle`: the server's own limit.
const SERVER_SPAN: f64 = 25.0;
/// `SuperGlueRemovalPacket.handle`: how far the player may be from the glue removed.
const REMOVAL_RANGE: f64 = 32.0;
const FILE: &str = "glue.txt";
const KEY: &str = "HorizonGlue";
pub const ITEM: &str = "create:super_glue";

/// One glued area, both corners inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Glue {
    pub lo: [i32; 3],
    pub hi: [i32; 3],
}

impl Glue {
    pub fn new(a: [i32; 3], b: [i32; 3]) -> Glue {
        Glue {
            lo: [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])],
            hi: [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])],
        }
    }

    pub fn contains(&self, p: [i32; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.lo[i] && p[i] <= self.hi[i])
    }

    /// `SuperGlueEntity.isGlued`: both blocks lie in the area.
    pub fn joins(&self, a: [i32; 3], b: [i32; 3]) -> bool {
        self.contains(a) && self.contains(b)
    }

    /// The entity's position (`resetPositionToBB`): the box's bottom centre.
    pub fn position(&self) -> [f64; 3] {
        [
            (self.lo[0] as f64 + self.hi[0] as f64 + 1.0) / 2.0,
            self.lo[1] as f64,
            (self.lo[2] as f64 + self.hi[2] as f64 + 1.0) / 2.0,
        ]
    }
}

/// `BlockPos.closerThan`: the centres' distance under `d`.
pub fn closer_than(a: [i32; 3], b: [i32; 3], d: f64) -> bool {
    let s: f64 = (0..3).map(|i| ((a[i] - b[i]) as f64).powi(2)).sum();
    s < d * d
}

/// `SuperGlueEntity.isSideSticky`: faces that hold what is in front of them without glue.
pub fn is_side_sticky(host: &dyn Host, level: LevelRef, pos: [i32; 3], d: Dir) -> bool {
    let id = id_at(host, level, pos);
    let facing = || {
        level
            .block_property(host, pos, "facing")
            .and_then(|f| Dir::parse(&f))
    };
    match id.as_str() {
        "create:sticky_mechanical_piston"
        | "create:sticker"
        | "create:gantry_carriage"
        | "create:mechanical_bearing"
        | "create:windmill_bearing"
        | "create:clockwork_bearing" => facing() == Some(d),
        "minecraft:slime_block" | "minecraft:honey_block" => true,
        "create:cart_assembler" => d == Dir::Up,
        _ if super::chassis::is_chassis(&id) => super::chassis::axis_at(host, level, pos)
            .and_then(|axis| super::chassis::glueable_side(&id, axis, d))
            .is_some_and(|k| level.block_property(host, pos, k).as_deref() == Some("true")),
        _ => false,
    }
}

/// `SuperGlueEntity.isValidFace`: glue can hold the block by this face.
pub fn is_valid_face(host: &dyn Host, level: LevelRef, pos: [i32; 3], d: Dir) -> bool {
    if attached_towards(host, level, pos, d) {
        return true;
    }
    movement_necessary(host, level, pos) && !not_supportive(host, level, pos, d)
}

fn step(p: [i32; 3], d: Dir) -> [i32; 3] {
    let n = d.normal();
    [p[0] + n[0], p[1] + n[1], p[2] + n[2]]
}

/// `SuperGlueSelectionHelper.searchGlueGroup`: the blocks joined to `start` inside the box to
/// `end` (and, with `other` glue, through it and through sticky faces). None when only the one
/// block at `end` is reached.
pub fn search_group(
    host: &dyn Host,
    level: LevelRef,
    start: [i32; 3],
    end: [i32; 3],
    other: Option<&[Glue]>,
) -> Option<HashSet<[i32; 3]>> {
    let bb = Glue::new(start, end);
    let mut frontier = std::collections::VecDeque::from([start]);
    let mut visited = HashSet::from([start]);
    let mut attached = HashSet::new();
    while let Some(pos) = frontier.pop_front() {
        attached.insert(pos);
        if attached.len() > super::MAX_BLOCKS {
            break;
        }
        for d in Dir::ALL {
            let next = step(pos, d);
            let glued = other.is_some_and(|g| g.iter().any(|g| g.joins(pos, next)));
            let sticky = (other.is_some() && is_side_sticky(host, level, pos, d))
                || is_side_sticky(host, level, next, d.opposite());
            if (sticky || glued || bb.contains(next))
                && movement_necessary(host, level, next)
                && is_valid_face(host, level, pos, d)
                && is_valid_face(host, level, next, d.opposite())
                && visited.insert(next)
            {
                frontier.push_back(next);
            }
        }
    }
    if attached.len() < 2 && attached.contains(&end) {
        return None;
    }
    Some(attached)
}

/// The glued areas of every level, by dimension, read from the world once.
#[derive(Default)]
pub struct Glues {
    areas: Mutex<Option<HashMap<String, Vec<Glue>>>>,
}

fn parse(text: &str) -> HashMap<String, Vec<Glue>> {
    let mut out: HashMap<String, Vec<Glue>> = HashMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 7 {
            continue;
        }
        let n: Vec<i32> = parts[1..].iter().filter_map(|p| p.parse().ok()).collect();
        if n.len() == 6 {
            out.entry(parts[0].to_owned())
                .or_default()
                .push(Glue::new([n[0], n[1], n[2]], [n[3], n[4], n[5]]));
        }
    }
    out
}

/// The player's eye (`Player.getEyePosition`).
fn eye(host: &dyn Host, player: PlayerRef) -> Option<[f64; 3]> {
    let e = player.entity();
    let p = e.position(host)?;
    let h = e.eye_height(host).unwrap_or(1.62);
    Some([p[0], p[1] + h, p[2]])
}

/// `Player.canInteractWithBlock(pos, extra)`: the block's box within reach plus `extra`.
fn can_interact_with_block(host: &dyn Host, player: PlayerRef, pos: [i32; 3], extra: f64) -> bool {
    let Some(eye) = eye(host, player) else {
        return false;
    };
    let reach = if player.has_infinite_materials(&*host) == Some(true) { 5.0 } else { 4.5 };
    let d2: f64 = (0..3)
        .map(|i| {
            let (lo, hi) = (pos[i] as f64, pos[i] as f64 + 1.0);
            let c = eye[i].clamp(lo, hi);
            (eye[i] - c).powi(2)
        })
        .sum();
    d2 < (reach + extra).powi(2)
}

fn holds_glue(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<mod_api::ItemStack> {
    mod_api::LivingRef::new(player.entity())
        .hand_item(host, hand)
        .filter(|s| s.item().id(host) == ITEM)
}

/// `ItemStack.hurtAndBreak` on the glue in `hand`: worn by `amount`, gone with the break sound
/// when it runs out. Nothing in creative (`SuperGlueSelectionHelper.collectGlueFromInventory`).
fn wear(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, amount: i32) {
    if player.has_infinite_materials(&*host) == Some(true) {
        return;
    }
    for _ in 0..amount {
        let Some(stack) = holds_glue(&*host, player, hand) else {
            return;
        };
        crate::processing::application::use_up(host, player.uuid(), hand, &stack);
    }
}

impl Glues {
    fn with<R>(
        &self,
        host: &dyn ServerHost,
        f: impl FnOnce(&mut HashMap<String, Vec<Glue>>) -> R,
    ) -> R {
        let mut areas = self.areas.lock().unwrap();
        let map = areas.get_or_insert_with(|| {
            mod_api::ConfigPath::new(FILE)
                .ok()
                .and_then(|p| host.world_data_files().read(&p).ok())
                .map(|b| parse(&String::from_utf8_lossy(&b)))
                .unwrap_or_default()
        });
        f(map)
    }

    /// The level's glued areas as `glue_view` sends them.
    pub fn encoded(&self, host: &dyn ServerHost, dimension: &str) -> String {
        self.of(host, dimension)
            .iter()
            .map(|g| {
                format!(
                    "{} {} {} {} {} {}",
                    g.lo[0], g.lo[1], g.lo[2], g.hi[0], g.hi[1], g.hi[2]
                )
            })
            .collect::<Vec<_>>()
            .join(";")
    }

    fn save(&self, host: &dyn ServerHost) {
        super::glue_view::changed();
        let text = self.with(host, |map| {
            let mut s = String::new();
            for (dim, list) in map.iter() {
                for g in list {
                    s.push_str(&format!(
                        "{dim} {} {} {} {} {} {}\n",
                        g.lo[0], g.lo[1], g.lo[2], g.hi[0], g.hi[1], g.hi[2]
                    ));
                }
            }
            s
        });
        if let Ok(p) = mod_api::ConfigPath::new(FILE) {
            let _ = host.world_data_files().write(&p, text.as_bytes());
        }
    }

    pub fn of(&self, host: &dyn ServerHost, dimension: &str) -> Vec<Glue> {
        self.with(host, |m| m.get(dimension).cloned().unwrap_or_default())
    }

    pub fn add(&self, host: &dyn ServerHost, dimension: &str, glue: Glue) {
        self.with(host, |m| {
            m.entry(dimension.to_owned()).or_default().push(glue)
        });
        self.save(host);
    }

    /// Removes one area equal to `glue`; false when there is none.
    pub fn remove(&self, host: &dyn ServerHost, dimension: &str, glue: Glue) -> bool {
        let removed = self.with(host, |m| {
            let Some(list) = m.get_mut(dimension) else {
                return false;
            };
            match list.iter().position(|g| *g == glue) {
                Some(i) => {
                    list.remove(i);
                    true
                }
                None => false,
            }
        });
        if removed {
            self.save(host);
        }
        removed
    }

    /// `SuperGlueSelectionPacket.handle`: the client confirmed the box `from`..`to`.
    pub fn select(&self, host: &mut dyn ServerHost, player: PlayerRef, from: [i32; 3], to: [i32; 3]) {
        if !can_interact_with_block(&*host, player, to, 2.0) || !closer_than(to, from, SERVER_SPAN) {
            return;
        }
        let Some(level) = player.level(&*host) else {
            return;
        };
        let Some(group) = search_group(&*host, level, from, to, None) else {
            return;
        };
        if !group.contains(&to) {
            return;
        }
        let creative = player.has_infinite_materials(&*host) == Some(true);
        if !creative && holds_glue(&*host, player, Hand::Main).is_none() {
            return;
        }
        // `collectGlueFromInventory` ignores `simulate`: the check before the use wears the
        // glue too, two uses per area.
        wear(host, player, Hand::Main, 2);
        let dim = level.dimension_id().to_owned();
        self.add(&*host, &dim, Glue::new(from, to));
    }

    /// `SuperGlueRemovalPacket.handle`: the client punched `glue`.
    pub fn remove_by(&self, host: &mut dyn ServerHost, player: PlayerRef, glue: Glue, sound: [i32; 3]) {
        let Some(level) = player.level(&*host) else {
            return;
        };
        let Some(p) = player.entity().position(&*host) else {
            return;
        };
        let at = glue.position();
        let d2: f64 = (0..3).map(|i| (p[i] - at[i]).powi(2)).sum();
        if d2 > REMOVAL_RANGE * REMOVAL_RANGE {
            return;
        }
        let dim = level.dimension_id().to_owned();
        if self.remove(&*host, &dim, glue) {
            let at = [sound[0] as f64 + 0.5, sound[1] as f64 + 0.5, sound[2] as f64 + 0.5];
            let _ = level.play_sound(host, "create:slime_added", at, mod_api::SoundSource::Neutral, 0.5, 0.5);
        }
    }

    /// `SuperGlueHandler.glueInOffHandAppliesOnBlockPlace`: a player placing a block with super
    /// glue in the off hand glues it to the block it was placed against. True cancels the
    /// placement (the block the view reaches isn't the one placed against).
    pub fn placed(&self, host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> bool {
        if holds_glue(&*host, player, Hand::Off).is_none() {
            return false;
        }
        let main = mod_api::LivingRef::new(player.entity()).hand_item(&*host, Hand::Main);
        if main.is_some_and(|s| s.item().id(&*host) == "create:wrench") {
            return false;
        }
        let Some(level) = player.level(&*host) else {
            return false;
        };
        let (Some(eye), Some(look)) = (eye(&*host, player), player.entity().view_vector(&*host)) else {
            return false;
        };
        let reach = if player.has_infinite_materials(&*host) == Some(true) { 5.0 } else { 4.5 };
        // The ray through the level with the placed block's cell empty: the first neighbour of
        // it the view enters is the block it was placed against (blocks taken as full cubes).
        let Some((glue_pos, face)) = Dir::ALL
            .into_iter()
            .filter_map(|d| {
                let p = step(pos, d);
                if !movement_necessary(&*host, level, p) {
                    return None;
                }
                let t = enter_box(eye, look, p)?;
                (t <= reach).then_some((t, p, d.opposite()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p, face)| (p, face))
        else {
            return false;
        };
        if step(glue_pos, face) != pos {
            return true;
        }
        let dim = level.dimension_id().to_owned();
        if self.of(&*host, &dim).iter().any(|g| g.joins(glue_pos, pos)) {
            return false;
        }
        if !is_valid_face(&*host, level, glue_pos, face) {
            return false;
        }
        self.add(&*host, &dim, Glue::new(glue_pos, pos));
        wear(host, player, Hand::Off, 1);
        let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        let _ = level.play_sound(host, "create:slime_added", at, mod_api::SoundSource::Blocks, 0.5, 0.75);
        false
    }

    /// Takes the areas holding any of `blocks` into `nbt`, relative to `anchor`.
    pub fn take(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        blocks: &[[i32; 3]],
        anchor: [i32; 3],
        nbt: &mut Compound,
    ) {
        self.take_as(host, dimension, blocks, anchor, nbt, KEY);
    }

    /// `take` under its own key (a controller with two structures: the clockwork bearing).
    pub fn take_as(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        blocks: &[[i32; 3]],
        anchor: [i32; 3],
        nbt: &mut Compound,
        key: &str,
    ) {
        let taken = self.with(host, |m| {
            let list = m.entry(dimension.to_owned()).or_default();
            let (taken, kept): (Vec<Glue>, Vec<Glue>) = list
                .iter()
                .partition(|g| blocks.iter().any(|b| g.contains(*b)));
            *list = kept;
            taken
        });
        if taken.is_empty() {
            nbt.remove(&key.into());
            return;
        }
        let list = taken
            .iter()
            .map(|g| {
                let r = |p: [i32; 3]| [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]];
                let (a, b) = (r(g.lo), r(g.hi));
                Tag::IntArray(vec![a[0], a[1], a[2], b[0], b[1], b[2]].into())
            })
            .collect();
        nbt.insert(key.into(), Tag::List(list));
        self.save(host);
    }

    /// Puts the areas `take` kept in `nbt` back where the structure landed (`report`).
    pub fn restore(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        nbt: &mut Compound,
        report: &DisassemblyReport,
    ) {
        self.restore_as(host, dimension, nbt, report, KEY);
    }

    /// `restore` from its own key.
    pub fn restore_as(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        nbt: &mut Compound,
        report: &DisassemblyReport,
        key: &str,
    ) {
        let Some(Tag::List(list)) = nbt.remove(&key.into()) else {
            return;
        };
        let q = mod_api::quarter_turns_quaternion(report.quarter_turns);
        let place = |v: [i32; 3]| {
            let r = mod_api::quaternion_rotate(q, [v[0] as f64, v[1] as f64, v[2] as f64]);
            [
                report.anchor[0] + r[0].round() as i32,
                report.anchor[1] + r[1].round() as i32,
                report.anchor[2] + r[2].round() as i32,
            ]
        };
        let glues: Vec<Glue> = list
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 6 => Some(Glue::new(
                    place([v[0], v[1], v[2]]),
                    place([v[3], v[4], v[5]]),
                )),
                _ => None,
            })
            .collect();
        if glues.is_empty() {
            return;
        }
        self.with(host, |m| {
            m.entry(dimension.to_owned()).or_default().extend(glues)
        });
        self.save(host);
    }
}

/// Where a ray from `from` along `dir` enters the unit box at `p`, in ray lengths.
pub fn enter_box(from: [f64; 3], dir: [f64; 3], p: [i32; 3]) -> Option<f64> {
    enter_aabb(from, dir, p.map(f64::from), p.map(|v| v as f64 + 1.0))
}

/// Where a ray from `from` along `dir` enters the box `lo`..`hi` (`AABB.clip`), in ray lengths.
pub fn enter_aabb(from: [f64; 3], dir: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> Option<f64> {
    let (mut near, mut far) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if from[i] < lo[i] || from[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((lo[i] - from[i]) / dir[i], (hi[i] - from[i]) / dir[i]);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
    }
    (near <= far).then_some(near)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glue_files_round_trip_and_join_inside_only() {
        let m = parse("minecraft:overworld 0 0 0 2 1 0\nbad line\n");
        let g = m["minecraft:overworld"][0];
        assert!(g.joins([0, 0, 0], [1, 0, 0]));
        assert!(!g.joins([2, 1, 0], [3, 1, 0]));
    }

    #[test]
    fn selections_reach_closer_than_24_blocks_between_centres() {
        assert!(closer_than([0, 0, 0], [23, 0, 0], MAX_SPAN));
        assert!(!closer_than([0, 0, 0], [24, 0, 0], MAX_SPAN));
        // Per axis 20 is fine; together they're too far.
        assert!(!closer_than([0, 0, 0], [20, 20, 0], MAX_SPAN));
    }
}
