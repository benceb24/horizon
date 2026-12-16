//! Train assembly and disassembly (`StationBlockEntity.refreshAssemblyInfo`, `trackClicked`,
//! `assemble`, `tryEnterAssemblyMode`, `CarriageContraption.assemble`, `Train.disassemble`).
//!
//! A station in assembly mode looks along its track (the assembly direction: the track's axis,
//! the way the station's target faces) for track of the same shape, up to
//! [`MAX_ASSEMBLY_LENGTH`] blocks, and for bogeys standing on it. Assembling makes one carriage
//! per bogey or pair of bogeys: Create's contraption search from the first bogey (glue, sticky
//! and attached blocks, and the blocks before and behind a bogey along the track), taken out of
//! the level as one moving structure of kind [`super::train::CARRIAGE_KIND`] whose anchor is the
//! carriage's first bogey and whose pivot is that block's bottom centre. Each bogey's two wheel
//! points are placed on the graph as Create places its `TravellingPoint`s, for T4 to move.

use std::collections::HashSet;

use mod_api::{Compound, Host, LevelRef, MovingStructureId, ServerHost, StructureAssembly, StructurePose, Tag, Text};

use super::bogey;
use super::train::{self, Bogey, Carriage, Point, Train, CARRIAGE_KIND};
use crate::contraptions;
use crate::kinetics::geometry::Dir;
use crate::trains::graph::location::{dim, read_block_pos, NodeLoc};
use crate::trains::graph::tracks::{self, TrackBlock, TrackWorld};
use crate::trains::track::mth::{self, V3};

/// `trains.maxAssemblyLength`'s default.
pub const MAX_ASSEMBLY_LENGTH: i32 = 128;
/// `trains.maxBogeyCount`'s default.
pub const MAX_BOGEY_COUNT: usize = 20;
/// Over this many structures in a level, a train isn't assembled (plan risk 4: the engine holds
/// 256).
pub const MAX_LEVEL_STRUCTURES: usize = 200;

/// A bogey found on the assembly track: how far along it is (`bogeyLocations`), its block
/// (`bogeyTypes`) and whether it hangs under the track (`upsideDownBogeys`).
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub at: i32,
    pub kind: String,
    pub upside_down: bool,
}

/// What `refreshAssemblyInfo` finds.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// `assemblyDirection`.
    pub dir: Dir,
    /// The station's target track.
    pub track: [i32; 3],
    /// `assemblyLength`.
    pub length: i32,
    pub bogeys: Vec<Found>,
}

impl Info {
    /// `isValidBogeyOffset`: a new bogey `i` blocks along the track may go there.
    pub fn valid_bogey_offset(&self, i: i32) -> bool {
        if (i < 3 || self.bogeys.is_empty()) && i != 0 {
            return false;
        }
        !self.bogeys.iter().any(|b| i >= b.at - 2 && i <= b.at + 2)
    }

    /// `assemblyAreas`' box: from the block after the target to the end of the assembly track.
    pub fn area(&self) -> Option<([i32; 3], [i32; 3])> {
        if self.length <= 0 {
            return None;
        }
        let start = contraptions::add(self.track, self.dir, 1);
        let end = contraptions::add(start, self.dir, self.length - 1);
        Some((std::array::from_fn(|i| start[i].min(end[i])), std::array::from_fn(|i| start[i].max(end[i]))))
    }

    pub fn contains(&self, pos: [i32; 3]) -> bool {
        self.area().is_some_and(|(lo, hi)| (0..3).all(|i| pos[i] >= lo[i] && pos[i] <= hi[i]))
    }

    /// The form clients get: `Dir`, `Length`, `Track`, `Bogeys` (offsets).
    pub fn to_nbt(&self, station: [i32; 3]) -> Compound {
        let mut c = Compound::new();
        c.insert("Dir".into(), Tag::String(self.dir.name().into()));
        c.insert("Length".into(), Tag::Int(self.length));
        c.insert("Track".into(), Tag::IntArray(vec![self.track[0] - station[0], self.track[1] - station[1], self.track[2] - station[2]]));
        c.insert("Bogeys".into(), Tag::IntArray(self.bogeys.iter().map(|b| b.at).collect()));
        c
    }

    pub fn from_nbt(c: &Compound, station: [i32; 3]) -> Option<Info> {
        let dir = match c.get(&"Dir".into()) {
            Some(Tag::String(s)) => Dir::parse(&s.to_string_lossy())?,
            _ => return None,
        };
        let length = match c.get(&"Length".into()) {
            Some(Tag::Int(i)) => *i,
            _ => 0,
        };
        let t = c.get(&"Track".into()).and_then(read_block_pos)?;
        let bogeys = match c.get(&"Bogeys".into()) {
            Some(Tag::IntArray(v)) => v.iter().map(|&at| Found { at, kind: bogey::SMALL.into(), upside_down: false }).collect(),
            _ => Vec::new(),
        };
        Some(Info { dir, track: [station[0] + t[0], station[1] + t[1], station[2] + t[2]], length, bogeys })
    }
}

/// The station's target: its track block and whether it faces the axis' positive way.
pub fn target(nbt: &Compound, station: [i32; 3]) -> Option<([i32; 3], bool)> {
    let t = nbt.get(&"TargetTrack".into()).and_then(read_block_pos)?;
    let front = matches!(nbt.get(&"TargetDirection".into()), Some(Tag::Byte(b)) if *b != 0);
    Some(([station[0] + t[0], station[1] + t[1], station[2] + t[2]], front))
}

/// The nearest direction to `v` (`Direction.getNearest`).
pub fn nearest(v: V3) -> Dir {
    let mut best = Dir::North;
    let mut best_dot = f64::MIN;
    for d in Dir::ALL {
        let n = d.normal();
        let dot = v[0] * f64::from(n[0]) + v[1] * f64::from(n[1]) + v[2] * f64::from(n[2]);
        if dot > best_dot {
            best_dot = dot;
            best = d;
        }
    }
    best
}

/// The station's target track, if a track is there (`hasValidTrack`), and its assembly
/// direction (`getAssemblyDirection`).
pub fn assembly_direction(host: &dyn Host, level: LevelRef, nbt: &Compound, station: [i32; 3]) -> Option<(Dir, [i32; 3], TrackBlock)> {
    let (track_pos, front) = target(nbt, station)?;
    let track = tracks::read_track(host, level, track_pos)?;
    let axis = mth::scale(mth::normalize(track.axes()[0]), if front { 1.0 } else { -1.0 });
    Some((nearest(axis), track_pos, track))
}

/// `tryEnterAssemblyMode`: the target track runs along one axis (not diagonal, not sloped, not
/// a curve target).
pub fn can_assemble_here(host: &dyn Host, level: LevelRef, nbt: &Compound, station: [i32; 3]) -> bool {
    if nbt.contains_key(&"Bezier".into()) {
        return false;
    }
    let Some((_, _, track)) = assembly_direction(host, level, nbt, station) else { return false };
    track.axes()[0].iter().filter(|v| **v != 0.0).count() == 1
}

/// A track block's state as `TrackBlock.trackEquals` compares them: its block, `shape` and
/// `waterlogged` (its `turn` left out).
fn track_key(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(String, Option<String>, Option<String>)> {
    let id = level.block(host, pos)?.id(host);
    tracks::material_of(&id)?;
    Some((id, level.block_property(host, pos, "shape"), level.block_property(host, pos, "waterlogged")))
}

/// `TrackShape.getNormal` as a block offset (`BlockPos.containing`): up for flat track.
fn up_normal(track: &TrackBlock) -> [i32; 3] {
    mth::containing(track.shape.normal_exact())
}

/// `refreshAssemblyInfo`.
pub fn refresh(host: &dyn Host, level: LevelRef, station: [i32; 3], nbt: &Compound) -> Option<Info> {
    let (dir, track_pos, track) = assembly_direction(host, level, nbt, station)?;
    let key = track_key(host, level, track_pos)?;
    let up = up_normal(&track);
    let down = [up[0], -up[1], up[2]];
    let mut current = contraptions::add(track_pos, dir, 1);
    let mut length = 0;
    let mut bogeys = Vec::new();
    for i in 0..MAX_ASSEMBLY_LENGTH {
        if i == MAX_ASSEMBLY_LENGTH - 1 {
            length = i;
            break;
        }
        if track_key(host, level, current).as_ref() != Some(&key) {
            length = (i - 1).max(0);
            break;
        }
        if bogeys.len() < MAX_BOGEY_COUNT {
            let above = mth::ipos_add(current, up);
            let below = mth::ipos_add(current, down);
            let id = contraptions::id_at(host, level, above);
            if bogey::is_bogey(&id) {
                bogeys.push(Found { at: i, kind: id, upside_down: false });
            } else {
                // Upside-down bogeys (`canBeUpsideDown`) don't exist in the standard style.
                let _ = below;
            }
        }
        current = contraptions::add(current, dir, 1);
    }
    Some(Info { dir, track: track_pos, length, bogeys })
}

/// What a click on a track in the assembly area did (`trackClicked`).
pub enum Clicked {
    /// Nothing: the click goes on to the item.
    Pass,
    /// A bogey was placed (casing used up in survival) or changed size.
    Done,
    /// Refused with an action bar message (translation key).
    Message(&'static str),
}

/// `trackClicked`: a click with `held` (the item's id) at the track block `pos` of the
/// assembly area. `creative` players need no casing; `look_up` is `getViewXRot < 0`.
pub fn track_clicked(host: &mut dyn ServerHost, level: LevelRef, info: &Info, pos: [i32; 3], held: &str, creative: bool) -> Clicked {
    if !info.contains(pos) {
        return Clicked::Pass;
    }
    let Some(track) = tracks::read_track(&*host, level, pos) else { return Clicked::Pass };
    let up = up_normal(&track);
    let offset = (0..3).map(|i| (pos[i] - info.track[i]).abs()).sum::<i32>() - 1;
    if !info.valid_bogey_offset(offset) {
        // Clicking near a bogey switches its size.
        for i in -1..=1 {
            let bogey_pos = mth::ipos_add(contraptions::add(pos, info.dir, i), up);
            if bogey::is_bogey(&contraptions::id_at(&*host, level, bogey_pos)) {
                if bogey::cycle_size(host, level, bogey_pos) {
                    return Clicked::Done;
                }
                return Clicked::Message("bogey.style.no_other_sizes");
            }
        }
        return Clicked::Pass;
    }
    if !creative && held != "create:railway_casing" {
        return Clicked::Message("train_assembly.requires_casing");
    }
    let target = mth::ipos_add(pos, up);
    let hardness = level.block(&*host, target).map(|b| b.id(&*host));
    if hardness.as_deref().is_some_and(|id| !contraptions::movement_allowed(id) && id != "minecraft:air") {
        return Clicked::Pass;
    }
    let _ = level.destroy_block(host, target, true, None, false);
    // `getBogeyAnchor`: a small bogey across the track (`axis` along it).
    let axis = if track.shape == crate::trains::track::shape::Shape::Xo { "x" } else { "z" };
    let wet = level.block_property(&*host, pos, "waterlogged").as_deref() == Some("true");
    let Some(state) = bogey::state(&*host, bogey::SMALL, axis, wet) else { return Clicked::Pass };
    let _ = level.set_block(host, target, state, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    let _ = level.play_sound(host, "minecraft:block.stone.place", mth::center(pos), mod_api::SoundSource::Blocks, 1.0, 0.8);
    Clicked::Message("train_assembly.bogey_created")
}

/// An assembly failure (`AssemblyException`) and the carriage it was in (`failedCarriageIndex`,
/// -1 for none).
#[derive(Clone, Debug)]
pub struct Failure {
    pub key: String,
    pub args: Vec<String>,
    pub carriage: i32,
}

impl Failure {
    fn new(key: &str, args: &[i32], carriage: i32) -> Failure {
        Failure { key: format!("create.{key}"), args: args.iter().map(i32::to_string).collect(), carriage }
    }

    fn gui(key: &str, args: Vec<String>, carriage: i32) -> Failure {
        Failure { key: format!("create.gui.assembly.exception.{key}"), args, carriage }
    }

    /// `Component.Serializer.toJson` of the message.
    pub fn json(&self) -> String {
        let with: Vec<String> = self.args.iter().map(|a| format!("\"{}\"", a.replace('"', "\\\""))).collect();
        if with.is_empty() {
            format!("{{\"translate\":\"{}\"}}", self.key)
        } else {
            format!("{{\"translate\":\"{}\",\"with\":[{}]}}", self.key, with.join(","))
        }
    }

    pub fn text(&self) -> Text {
        Text::translate(self.key.clone(), self.args.iter().map(|a| Text::literal(a.clone())).collect())
    }

    /// The message back from `json` (the key and its arguments).
    pub fn from_json(s: &str) -> Option<Failure> {
        let k = s.find("\"translate\":\"")? + 13;
        let end = s[k..].find('"')? + k;
        let key = s[k..end].to_owned();
        let mut args = Vec::new();
        if let Some(w) = s.find("\"with\":[") {
            let body = &s[w + 8..];
            let body = &body[..body.find(']').unwrap_or(body.len())];
            for part in body.split(',') {
                args.push(part.trim().trim_matches('"').to_owned());
            }
        }
        Some(Failure { key, args, carriage: -1 })
    }
}

/// Blocks a bogey holds on to along the track (`getStickySurfaces`: east and west for a bogey
/// along x).
fn sticky(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> [Dir; 2] {
    if level.block_property(host, pos, "axis").as_deref() == Some("x") { [Dir::East, Dir::West] } else { [Dir::South, Dir::North] }
}

/// `searchMovedStructure` from a bogey, with bogeys' sticky sides: every block the carriage
/// takes, in the order found. Err for a block that can't move or too many.
fn carriage_blocks(host: &dyn Host, level: LevelRef, anchor: [i32; 3], glue: &[contraptions::glue::Glue]) -> Result<Vec<[i32; 3]>, ()> {
    let exclude = HashSet::new();
    let mut frontier = vec![anchor];
    let mut found: Vec<[i32; 3]> = Vec::new();
    for _ in 0..8 {
        let blocks = contraptions::search(host, level, frontier.clone(), &exclude, glue).ok_or(())?;
        let mut more = Vec::new();
        for &b in &blocks {
            if !bogey::is_bogey(&contraptions::id_at(host, level, b)) {
                continue;
            }
            for d in sticky(host, level, b) {
                let n = contraptions::add(b, d, 1);
                if !blocks.contains(&n) && !frontier.contains(&n) && contraptions::movement_necessary(host, level, n) {
                    more.push(n);
                }
            }
        }
        found = blocks;
        if more.is_empty() {
            break;
        }
        frontier.extend(more);
    }
    Ok(found)
}

/// One carriage found by `assemble`, before anything is taken out of the level.
struct Planned {
    anchor: [i32; 3],
    blocks: Vec<[i32; 3]>,
    forward: bool,
    backward: bool,
    first: Bogey,
    second: Option<Bogey>,
    spacing: i32,
}

/// `assemble`: the train on the assembly track of the station at `station` (data `nbt`, bound to
/// point `station_id`), owned by `player`. Ok with the new train's id.
pub fn assemble(
    host: &mut dyn ServerHost,
    level: LevelRef,
    station: [i32; 3],
    nbt: &Compound,
    station_id: u128,
    player: Option<u128>,
) -> Result<u128, Failure> {
    let info = refresh(&*host, level, station, nbt).ok_or_else(|| Failure::new("train_assembly.frontmost_bogey_at_station", &[], -1))?;
    if info.bogeys.first().map(|b| b.at) != Some(0) {
        return Err(Failure::new("train_assembly.frontmost_bogey_at_station", &[], -1));
    }
    let d = dim(level.dimension_id());
    let world = tracks::HostWorld::new(&*host);
    let track = world.track(&d, info.track).ok_or_else(|| Failure::new("train_assembly.no_bogeys", &[], -1))?;
    let up = up_normal(&track);
    let center = mth::add(mth::bottom_center(info.track), [0.0, track.elevation(), 0.0]);
    let target_offset = info.dir.normal().map(f64::from);
    let mut location: Option<NodeLoc> = None;
    for end in tracks::connected(&world, &d, info.track, &track, true, None) {
        if mth::equal(0.0, mth::distance_sqr(target_offset, mth::normalize(mth::sub(end.loc.location(), center)))) {
            location = Some(end.loc);
        }
    }
    let Some(mut location) = location else {
        return Err(Failure::new("train_assembly.no_bogeys", &[], -1));
    };
    // The wheel points' distances from the station (`pointOffsets`).
    let mut offsets: Vec<f64> = Vec::new();
    let mut previous = -100;
    for (i, b) in info.bogeys.iter().enumerate() {
        if b.at - previous < 3 {
            return Err(Failure::new("train_assembly.bogeys_too_close", &[i as i32, i as i32 + 1], -1));
        }
        let size = bogey::wheel_point_spacing(&b.kind);
        offsets.push(f64::from(b.at) + 0.5 - size / 2.0);
        offsets.push(f64::from(b.at) + 0.5 + size / 2.0);
        previous = b.at;
    }
    // Walk the track in half blocks, placing each point on the edge behind the last node.
    let direction = target_offset;
    let mut points: Vec<Point> = Vec::new();
    let mut graph: Option<u128> = None;
    let mut second: Option<NodeLoc> = None;
    let walked = crate::trains::graph::with(&*host, |rw| -> Result<(), ()> {
        for j in 0..(info.length * 2 + 40) {
            let i = f64::from(j) / 2.0;
            if points.len() == offsets.len() {
                break;
            }
            let current = location.clone();
            location = NodeLoc::new(mth::add(location.location(), mth::scale(direction, 0.5)), &d);
            if graph.is_none() {
                graph = rw.graph_at(&current).map(|g| g.id);
            }
            let Some(g) = graph.and_then(|id| rw.graph(id)) else { continue };
            if !g.has(&current) {
                continue;
            }
            for index in points.len()..offsets.len() {
                let offset = offsets[index];
                if offset > i {
                    break;
                }
                let on_edge = i - offset;
                if second.is_none() {
                    for (other, edge) in g.connections(&current) {
                        if edge.is_turn() {
                            continue;
                        }
                        if mth::equal(mth::dot(mth::normalize(edge.direction(true)), direction), -1.0) {
                            second = Some(other.clone());
                        }
                    }
                }
                let Some(s) = second.clone() else { return Err(()) };
                if g.edge(&current, &s).is_none() {
                    return Err(());
                }
                points.push(Point { nodes: Some([current.clone(), s]), position: on_edge, upside_down: false });
            }
            second = Some(current);
        }
        Ok(())
    });
    if walked.is_err() || points.len() != offsets.len() {
        // Create logs "Cannot assemble" and gives no message.
        return Err(Failure::new("train_assembly.no_bogeys", &[], -1));
    }
    if points.is_empty() {
        return Err(Failure::new("train_assembly.no_bogeys", &[], -1));
    }
    // The carriages (`CarriageContraption.assemble`).
    let glue = crate::GLUE.of(&*host, level.dimension_id());
    let base = mth::ipos_add(info.track, up);
    let mut planned: Vec<Planned> = Vec::new();
    let mut spacing: Vec<i32> = Vec::new();
    let mut any_forward = false;
    let mut index = 0;
    while index < info.bogeys.len() {
        if index > 0 {
            spacing.push(info.bogeys[index].at - info.bogeys[index - 1].at);
        }
        let carriage = planned.len() as i32 + 1;
        let b = &info.bogeys[index];
        let anchor = contraptions::add(base, info.dir, b.at + 1);
        let blocks = carriage_blocks(&*host, level, anchor, &glue)
            .map_err(|_| Failure::gui("structureTooLarge", vec![contraptions::MAX_BLOCKS.to_string()], carriage))?;
        let ids: Vec<String> = blocks.iter().map(|p| contraptions::id_at(&*host, level, *p)).collect();
        let bogey_positions: Vec<[i32; 3]> = blocks.iter().zip(&ids).filter(|(_, id)| bogey::is_bogey(id)).map(|(p, _)| *p).collect();
        if blocks.len() <= 1 || bogey_positions.is_empty() {
            return Err(Failure::new("train_assembly.nothing_attached", &[index as i32 + 1], -1));
        }
        if bogey_positions.len() > 2 {
            return Err(Failure::new("train_assembly.too_many_bogeys", &[bogey_positions.len() as i32], carriage));
        }
        let (mut forward, mut backward, mut sideways) = (false, false, false);
        for (p, id) in blocks.iter().zip(&ids) {
            if id != "create:controls" {
                continue;
            }
            match level.block_property(&*host, *p, "facing").and_then(|f| Dir::parse(&f)) {
                Some(f) if f == info.dir => forward = true,
                Some(f) if f == info.dir.opposite() => backward = true,
                Some(_) => sideways = true,
                None => {}
            }
        }
        if sideways {
            return Err(Failure::new("train_assembly.sideways_controls", &[], carriage));
        }
        // The engine's limits (plan risk 4).
        let too_far = blocks.iter().any(|p| (0..3).any(|i| (p[i] - anchor[i]).abs() > mod_api::MOVING_STRUCTURE_MAX_REACH as i32));
        if too_far || blocks.len() > mod_api::MOVING_STRUCTURE_MAX_BLOCKS as usize {
            return Err(Failure::gui("structureTooLarge", vec![mod_api::MOVING_STRUCTURE_MAX_BLOCKS.to_string()], carriage));
        }
        any_forward |= forward;
        let data_of = |host: &dyn ServerHost, p: [i32; 3]| bogey::bogey_data(host.block_entity(level, p).and_then(|e| e.data(host)).as_ref());
        let first = Bogey::new(&b.kind, b.upside_down, data_of(&*host, anchor), [points[index * 2].clone(), points[index * 2 + 1].clone()]);
        let mut second_bogey = None;
        let mut bogey_spacing = 0;
        if let Some(&second_pos) = bogey_positions.get(1) {
            let next = info.bogeys.get(index + 1);
            let expected = next.map(|n| contraptions::add(base, info.dir, n.at + 1));
            if expected != Some(second_pos) {
                return Err(Failure::new("train_assembly.not_connected_in_order", &[], carriage));
            }
            let n = next.unwrap_or(b);
            bogey_spacing = n.at - b.at;
            second_bogey = Some(Bogey::new(
                &n.kind,
                n.upside_down,
                data_of(&*host, second_pos),
                [points[index * 2 + 2].clone(), points[index * 2 + 3].clone()],
            ));
            index += 1;
        } else if !bogey::allows_single_bogey_carriage(&b.kind) {
            return Err(Failure::new("train_assembly.single_bogey_carriage", &[], carriage));
        }
        planned.push(Planned { anchor, blocks, forward, backward, first, second: second_bogey, spacing: bogey_spacing });
        index += 1;
    }
    if !any_forward {
        return Err(Failure::new("train_assembly.no_controls", &[], -1));
    }
    if host.level_structures(level).len() + planned.len() > MAX_LEVEL_STRUCTURES {
        return Err(Failure::gui("structureTooLarge", vec![MAX_LEVEL_STRUCTURES.to_string()], -1));
    }
    // Take the carriages out of the level.
    let train_id = crate::trains::graph::with_mut(&*host, |rw| rw.random_uuid());
    let mut carriages: Vec<Carriage> = Vec::new();
    let mut made: Vec<MovingStructureId> = Vec::new();
    let double_ended = planned.iter().any(|p| p.backward);
    for (i, p) in planned.into_iter().enumerate() {
        // Bogeys say which bogey they are when drawn on the carriage.
        for &b in &p.blocks {
            let id = contraptions::id_at(&*host, level, b);
            if !bogey::is_bogey(&id) {
                continue;
            }
            let axis = level.block_property(&*host, b, "axis").unwrap_or_else(|| "z".into());
            if let Some(entity) = host.block_entity(level, b) {
                let mut write = Compound::new();
                write.insert("HorizonBogeyType".into(), Tag::String(id.as_str().into()));
                write.insert("HorizonBogeyAxis".into(), Tag::String(axis.as_str().into()));
                write.insert(bogey::BOGEY_DATA.into(), Tag::Compound(bogey::bogey_data(entity.data(&*host).as_ref())));
                let _ = entity.merge_data(host, write);
            }
        }
        let mut data = Compound::new();
        // `CarriageContraption.writeNBT`.
        data.insert("AssemblyDirection".into(), Tag::String(info.dir.name().to_uppercase().as_str().into()));
        data.insert("FrontControls".into(), Tag::Byte(i8::from(p.forward)));
        data.insert("BackControls".into(), Tag::Byte(i8::from(p.backward)));
        data.insert("FrontBlazeConductor".into(), Tag::Byte(0));
        data.insert("BackBlazeConductor".into(), Tag::Byte(0));
        data.insert("ConductorSeats".into(), Tag::List(Vec::new()));
        data.insert("Train".into(), crate::trains::graph::model::uuid_tag(train_id));
        data.insert("Carriage".into(), Tag::Int(i as i32));
        data.insert("BogeySpacing".into(), Tag::Int(p.spacing));
        crate::GLUE.take(&*host, level.dimension_id(), &p.blocks, p.anchor, &mut data);
        let assembly = StructureAssembly::new(p.anchor, p.blocks.clone(), [0.5, 0.0, 0.5]).with_kind(CARRIAGE_KIND).with_data(data);
        match host.assemble_structure(level, &assembly) {
            Ok(id) => {
                made.push(id);
                carriages.push(Carriage { bogeys: (p.first, p.second), spacing: p.spacing, structure: id.raw(), extra: Compound::new() });
            }
            Err(_) => {
                for id in made {
                    let _ = host.disassemble_structure(id);
                }
                return Err(Failure::gui("structureTooLarge", vec![mod_api::MOVING_STRUCTURE_MAX_BLOCKS.to_string()], i as i32 + 1));
            }
        }
    }
    let mut t = Train::new(train_id, player, graph, carriages, spacing, double_ended);
    if let Some(Tag::String(prev)) = nbt.get(&"PrevTrainName".into()) {
        t.name = train::Name::from_json(&prev.to_string_lossy());
        t.map_color = match nbt.get(&"PrevTrainColor".into()) {
            Some(Tag::Int(c)) => *c,
            _ => 0,
        };
    }
    t.station = Some(station_id);
    train::with_mut(&*host, |trains| trains.trains.push(t));
    Ok(train_id)
}

/// `Train.canDisassemble`: every carriage is a structure turned only by quarter turns about y.
pub fn can_disassemble(host: &dyn ServerHost, t: &Train) -> bool {
    t.carriages.iter().all(|c| {
        host.structure_info(MovingStructureId::from_raw(c.structure)).is_some_and(|info| {
            let q = info.pose.rotation;
            // Only a turn about y: x and z parts zero, and a multiple of 90 degrees.
            let yaw = 2.0 * q[1].atan2(q[3]);
            q[0].abs() < 1e-3 && q[2].abs() < 1e-3 && {
                let quarter = yaw / std::f64::consts::FRAC_PI_2;
                (quarter - quarter.round()).abs() < 1e-3
            }
        })
    })
}

/// `Train.disassemble`: the train's carriages put back along the assembly direction `dir` from
/// the block above the station's track `track`, as Create places them. False when a carriage
/// isn't there or turned.
pub fn disassemble(host: &mut dyn ServerHost, level: LevelRef, t: &Train, dir: Dir, track: [i32; 3]) -> bool {
    if !can_disassemble(&*host, t) {
        return false;
    }
    let pos = contraptions::add(track, Dir::Up, 1);
    let mut offset = 1;
    let n = t.carriages.len();
    for i in 0..n {
        let c = &t.carriages[if t.backwards { n - i - 1 } else { i }];
        let id = MovingStructureId::from_raw(c.structure);
        let Some(info) = host.structure_info(id) else { return false };
        let along = if t.backwards { offset + c.spacing } else { offset };
        let mut at = contraptions::add(pos, dir, along);
        if c.leading_upside_down() {
            at[1] -= 2;
        }
        let pose = StructurePose {
            position: [f64::from(at[0]) + info.pivot[0], f64::from(at[1]) + info.pivot[1], f64::from(at[2]) + info.pivot[2]],
            rotation: info.pose.rotation,
        };
        let _ = host.set_structure_pose(id, pose);
        let mut data = info.data.clone();
        crate::trains::driving::levers::set_open(host, id, false);
        if let Ok(report) = host.disassemble_structure(id) {
            crate::GLUE.restore(&*host, level.dimension_id(), &mut data, &report);
        }
        offset += c.spacing;
        if i < t.carriage_spacing.len() {
            offset += t.carriage_spacing[if t.backwards { t.carriage_spacing.len() - i - 1 } else { i }];
        }
    }
    train::with_mut(&*host, |trains| trains.remove(t.id));
    true
}


#[cfg(test)]
mod tests {
    use super::*;

    fn info(bogeys: &[i32]) -> Info {
        Info {
            dir: Dir::East,
            track: [0, 64, 0],
            length: 20,
            bogeys: bogeys.iter().map(|&at| Found { at, kind: bogey::SMALL.into(), upside_down: false }).collect(),
        }
    }

    #[test]
    fn bogeys_go_at_the_station_then_three_apart() {
        // `isValidBogeyOffset`: the first only at the station; then not within two of another.
        let empty = info(&[]);
        assert!(empty.valid_bogey_offset(0));
        assert!(!empty.valid_bogey_offset(4));
        let one = info(&[0]);
        assert!(!one.valid_bogey_offset(0));
        assert!(!one.valid_bogey_offset(2));
        assert!(one.valid_bogey_offset(3));
        assert!(one.valid_bogey_offset(7));
        let two = info(&[0, 6]);
        assert!(!two.valid_bogey_offset(5));
        assert!(!two.valid_bogey_offset(8));
        assert!(two.valid_bogey_offset(9));
    }

    #[test]
    fn the_area_starts_past_the_station() {
        let i = info(&[0]);
        assert!(!i.contains([0, 64, 0]));
        assert!(i.contains([1, 64, 0]));
        assert!(i.contains([20, 64, 0]));
        assert!(!i.contains([21, 64, 0]));
        let back = Info::from_nbt(&i.to_nbt([0, 65, 2]), [0, 65, 2]).unwrap();
        assert_eq!(back.track, i.track);
        assert_eq!(back.length, 20);
    }

    #[test]
    fn a_failure_reads_back() {
        let f = Failure::new("train_assembly.bogeys_too_close", &[1, 2], -1);
        let back = Failure::from_json(&f.json()).unwrap();
        assert_eq!(back.key, "create.train_assembly.bogeys_too_close");
        assert_eq!(back.args, vec!["1", "2"]);
    }
}
