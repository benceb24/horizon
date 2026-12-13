//! The chain conveyor's saved state and geometry (`ChainConveyorBlockEntity`,
//! `ChainConveyorPackage`, `ChainConveyorRoutingTable`), free of the game: the block entity's
//! tick in [`super::conveyor`] moves packages with these rules.
//!
//! Saved as Create saves it: `Connections` (the chains, relative positions), `LoopingPackages`
//! and `TravellingPackages` (`Target`, `Packages`), each package `{Position, Item}`; clients get
//! `NetID` too. Port keys: `HorizonReversed` (`reversed`, which Create keeps in memory),
//! `HorizonSent` (the game time packages were last sent, from which clients move them on).

use mod_api::{Compound, Tag};

use crate::kinetics::world::{f32_tag, get_f32, get_i32};

pub const CONNECTIONS: &str = "Connections";
pub const LOOPING: &str = "LoopingPackages";
pub const TRAVELLING: &str = "TravellingPackages";
pub const REVERSED: &str = "HorizonReversed";
pub const SENT: &str = "HorizonSent";
pub const DESTROY_EFFECT: &str = "DestroyEffect";

/// `maxChainConveyorLength`.
pub const MAX_LENGTH: f64 = 32.0;
/// `maxChainConveyorConnections`.
pub const MAX_CONNECTIONS: usize = 4;
/// `chainConveyorCapacity`.
pub const CAPACITY: usize = 20;

pub type Pos = [i32; 3];

pub fn neg(p: Pos) -> Pos {
    [-p[0], -p[1], -p[2]]
}

/// A package on a chain: where along it (degrees round the wheel while looping, blocks along
/// the chain while travelling), the item as saved, and its id for clients.
#[derive(Clone, Debug, PartialEq)]
pub struct Pkg {
    pub pos: f32,
    pub item: Compound,
    pub net: i32,
}

impl Pkg {
    pub fn new(pos: f32, item: Compound) -> Pkg {
        Pkg { pos, item, net: next_net_id() }
    }

    /// The package's address (`create:package_address`), "" without one.
    pub fn address(&self) -> String {
        item_address(&self.item)
    }

    fn write(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("Position".into(), f32_tag(self.pos));
        c.insert("Item".into(), Tag::Compound(self.item.clone()));
        c.insert("NetID".into(), Tag::Int(self.net));
        Tag::Compound(c)
    }

    fn read(t: &Tag) -> Option<Pkg> {
        let Tag::Compound(c) = t else { return None };
        let item = match c.get(&"Item".into()) {
            Some(Tag::Compound(i)) if !i.is_empty() => i.clone(),
            _ => return None,
        };
        let net = if c.contains_key(&"NetID".into()) { get_i32(c, "NetID") } else { next_net_id() };
        Some(Pkg { pos: get_f32(c, "Position"), item, net })
    }
}

/// The address in a saved package item.
pub fn item_address(item: &Compound) -> String {
    match item.get(&"components".into()) {
        Some(Tag::Compound(c)) => match c.get(&crate::packages::boxes::package::ADDRESS.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// `ChainConveyorPackage.netIdGenerator`.
fn next_net_id() -> i32 {
    use std::sync::atomic::{AtomicI32, Ordering};
    static NEXT: AtomicI32 = AtomicI32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed) + 1
}

/// `PackageItem.matchAddress(box, filter)` on a saved item.
pub fn matches(item: &Compound, filter: &str) -> bool {
    crate::packages::boxes::package::match_address(&item_address(item), filter)
}

pub fn pos_tag(p: Pos) -> Tag {
    Tag::IntArray(p.to_vec())
}

pub fn read_pos(t: Option<&Tag>) -> Option<Pos> {
    match t? {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        Tag::Compound(c) => Some([get_i32(c, "X"), get_i32(c, "Y"), get_i32(c, "Z")]),
        Tag::List(l) if l.len() == 3 => {
            let i = |t: &Tag| if let Tag::Int(v) = t { *v } else { 0 };
            Some([i(&l[0]), i(&l[1]), i(&l[2])])
        }
        _ => None,
    }
}

/// The chains of a conveyor (`Connections`), for the kinetic network's links.
pub fn links(nbt: &Compound) -> [Option<Pos>; 4] {
    let mut out = [None; 4];
    for (i, c) in connections(nbt).into_iter().take(4).enumerate() {
        out[i] = Some(c);
    }
    out
}

pub fn connections(nbt: &Compound) -> Vec<Pos> {
    match nbt.get(&CONNECTIONS.into()) {
        Some(Tag::List(l)) => l.iter().filter_map(|t| read_pos(Some(t))).collect(),
        _ => Vec::new(),
    }
}

/// A conveyor's chains and packages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conveyor {
    pub connections: Vec<Pos>,
    pub looping: Vec<Pkg>,
    pub travelling: Vec<(Pos, Vec<Pkg>)>,
    pub reversed: bool,
}

impl Conveyor {
    pub fn load(nbt: &Compound) -> Conveyor {
        let looping = match nbt.get(&LOOPING.into()) {
            Some(Tag::List(l)) => l.iter().filter_map(Pkg::read).collect(),
            _ => Vec::new(),
        };
        let mut travelling = Vec::new();
        if let Some(Tag::List(l)) = nbt.get(&TRAVELLING.into()) {
            for t in l {
                let Tag::Compound(c) = t else { continue };
                let Some(target) = read_pos(c.get(&"Target".into())) else { continue };
                let list: Vec<Pkg> = match c.get(&"Packages".into()) {
                    Some(Tag::List(p)) => p.iter().filter_map(Pkg::read).collect(),
                    _ => Vec::new(),
                };
                travelling.push((target, list));
            }
        }
        Conveyor {
            connections: connections(nbt),
            looping,
            travelling,
            reversed: matches!(nbt.get(&REVERSED.into()), Some(Tag::Byte(b)) if *b != 0),
        }
    }

    pub fn save(&self, nbt: &mut Compound) {
        nbt.insert(CONNECTIONS.into(), Tag::List(self.connections.iter().map(|p| pos_tag(*p)).collect()));
        nbt.insert(LOOPING.into(), Tag::List(self.looping.iter().map(Pkg::write).collect()));
        let travelling = self
            .travelling
            .iter()
            .map(|(target, list)| {
                let mut c = Compound::new();
                c.insert("Target".into(), pos_tag(*target));
                c.insert("Packages".into(), Tag::List(list.iter().map(Pkg::write).collect()));
                Tag::Compound(c)
            })
            .collect();
        nbt.insert(TRAVELLING.into(), Tag::List(travelling));
        nbt.insert(REVERSED.into(), Tag::Byte(self.reversed as i8));
    }

    pub fn package_count(&self) -> usize {
        self.looping.len() + self.travelling.len()
    }

    /// `canAcceptMorePackages` (Create counts the travelling lists, not their packages).
    pub fn can_accept_more(&self) -> bool {
        self.package_count() < CAPACITY
    }

    /// `canAcceptMorePackagesFromOtherConveyor`.
    pub fn can_accept_from_other(&self) -> bool {
        self.looping.len() < CAPACITY
    }

    pub fn travelling_mut(&mut self, target: Pos) -> &mut Vec<Pkg> {
        if let Some(i) = self.travelling.iter().position(|(t, _)| *t == target) {
            return &mut self.travelling[i].1;
        }
        self.travelling.push((target, Vec::new()));
        &mut self.travelling.last_mut().unwrap().1
    }

    /// `addTravellingPackage`: false when the chain isn't one of this conveyor's.
    pub fn add_travelling(&mut self, pkg: Pkg, connection: Pos) -> bool {
        if !self.connections.contains(&connection) {
            return false;
        }
        self.travelling_mut(connection).push(pkg);
        true
    }
}

/// `ConnectionStats`: where a chain leaves the wheel, how long it is, its two ends (world
/// coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub tangent: f32,
    pub length: f32,
    pub start: [f64; 3],
    pub end: [f64; 3],
}

/// `AngleHelper.getShortestAngleDiff`.
pub fn shortest_angle_diff(current: f64, target: f64) -> f32 {
    let current = current % 360.0;
    let target = target % 360.0;
    ((((target - current) % 360.0) + 540.0) % 360.0 - 180.0) as f32
}

/// `wrapAngle`.
pub fn wrap_angle(angle: f32) -> f32 {
    let a = angle % 360.0;
    if a < 0.0 { a + 360.0 } else { a }
}

/// `VecHelper.rotate(v, degrees, Axis.Y)`.
pub fn rotate_y(v: [f64; 3], degrees: f64) -> [f64; 3] {
    if degrees == 0.0 {
        return v;
    }
    let a = (degrees / 180.0 * std::f64::consts::PI) as f32;
    let (s, c) = (f64::from(a.sin()), f64::from(a.cos()));
    [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `Vec3.atBottomCenterOf`.
pub fn bottom_centre(p: Pos) -> [f64; 3] {
    [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]
}

/// `calculateConnectionStats` for the chain from `pos` to `pos + connection`.
pub fn stats(pos: Pos, connection: Pos, reversed: bool) -> Stats {
    let off_branch = 35.0f32;
    let sign = if reversed { -1.0 } else { 1.0 };
    let direction = (180.0 / std::f32::consts::PI) * (connection[0] as f64).atan2(connection[2] as f64) as f32;
    let angle = wrap_angle(direction - off_branch * sign);
    let opposite = wrap_angle(angle + 180.0 + 2.0 * off_branch * sign);
    let b = bottom_centre(pos);
    let r = rotate_y([0.0, 0.0, 1.25], angle as f64);
    let start = [b[0] + r[0], b[1] + r[1] + 0.375, b[2] + r[2]];
    let other = [pos[0] + connection[0], pos[1] + connection[1], pos[2] + connection[2]];
    let b2 = bottom_centre(other);
    let r2 = rotate_y([0.0, 0.0, 1.25], opposite as f64);
    let end = [b2[0] + r2[0], b2[1] + r2[1] + 0.375, b2[2] + r2[2]];
    Stats { tangent: angle, length: dist(start, end) as f32, start, end }
}

/// `getPackagePosition`: a looping package round the wheel, a travelling one along its chain.
pub fn package_position(pos: Pos, chain_pos: f32, travel: Option<&Stats>) -> [f64; 3] {
    match travel {
        None => {
            let b = bottom_centre(pos);
            let r = rotate_y([0.0, 0.375, 0.875], chain_pos as f64);
            [b[0] + r[0], b[1] + r[1], b[2] + r[2]]
        }
        Some(s) => {
            let d = [s.end[0] - s.start[0], s.end[1] - s.start[1], s.end[2] - s.start[2]];
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
            let t = (s.length.min(chain_pos)) as f64;
            [s.start[0] + d[0] / l * t, s.start[1] + d[1] / l * t, s.start[2] + d[2] / l * t]
        }
    }
}

/// `loopThresholdCrossed`.
pub fn loop_threshold_crossed(now: f32, prev: f32, off_branch: f32, reversed: bool) -> bool {
    let sign = |v: f32| if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 };
    let s1 = sign(shortest_angle_diff(off_branch as f64, prev as f64));
    let s2 = sign(shortest_angle_diff(off_branch as f64, now as f64));
    let not_crossed = (s1 >= s2 && !reversed) || (s1 <= s2 && reversed);
    !not_crossed
}

/// `getChainCost`.
pub fn chain_cost(connection: Pos) -> u32 {
    let l = ((connection[0] * connection[0] + connection[1] * connection[1] + connection[2] * connection[2]) as f64).sqrt();
    ((l / 2.5).round() as i64).max(1) as u32
}

/// `forPointsAlongChains`: `positions` points along the chain's two strands.
pub fn points_along(origin: Pos, s: &Stats, positions: u32) -> Vec<[f64; 3]> {
    let start = s.start;
    let dir = [s.end[0] - start[0], s.end[1] - start[1], s.end[2] - start[2]];
    let o = [origin[0] as f64 + 0.5, origin[1] as f64 + 0.5, origin[2] as f64 + 0.5];
    // `direction.cross(UP).normalize()`.
    let n = [-dir[2], 0.0, dir[0]];
    let nl = (n[0] * n[0] + n[2] * n[2]).sqrt().max(1e-9);
    let n = [n[0] / nl, 0.0, n[2] / nl];
    let off = [start[0] - o[0], start[1] - o[1], start[2] - o[2]];
    let dot = n[0] * off[0] + n[2] * off[2];
    let start2 = [o[0] + off[0] - 2.0 * dot * n[0], o[1] + off[1], o[2] + off[2] - 2.0 * dot * n[2]];
    let mut out = Vec::new();
    for first in [true, false] {
        let mut steps = positions / 2;
        if first {
            steps += positions % 2;
        }
        let from = if first { start } else { start2 };
        for i in 0..steps {
            let t = (0.5 + i as f64) / steps as f64;
            out.push([from[0] + dir[0] * t, from[1] + dir[1] * t, from[2] + dir[2] * t]);
        }
    }
    out
}

/// `ChainConveyorConnectionHandler.validateAndConnect`'s geometric checks, from `first` to `pos`:
/// None when the chain may be laid, else Create's message key.
pub fn connection_problem(first: Pos, pos: Pos) -> Option<&'static str> {
    if first == pos {
        return Some("");
    }
    let d = [(pos[0] - first[0]) as f64, (pos[1] - first[1]) as f64, (pos[2] - first[2]) as f64];
    let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    // `BlockPos.closerThan`: centres closer than the distance.
    if l2 >= MAX_LENGTH * MAX_LENGTH {
        return Some("chain_conveyor.too_far");
    }
    if l2 < 2.5 * 2.5 {
        return Some("chain_conveyor.too_close");
    }
    let horizontal = (d[0] * d[0] + d[2] * d[2]).sqrt() - 1.5;
    if horizontal <= 0.0 {
        return Some("chain_conveyor.cannot_connect_vertically");
    }
    if d[1].abs() / horizontal > 1.0 {
        return Some("chain_conveyor.too_steep");
    }
    None
}

/// `ChainConveyorRoutingTable`: which chain leads to which address, learnt from neighbours.
#[derive(Clone, Debug, Default)]
pub struct RoutingTable {
    pub entries: Vec<Entry>,
    pub last_update: i32,
    pub changed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub port: String,
    pub distance: i32,
    pub next: Pos,
    pub timeout: i32,
    pub end_of_route: bool,
}

pub const ENTRY_TIMEOUT: i32 = 100;
pub const PORT_ENTRY_TIMEOUT: i32 = 20;

impl RoutingTable {
    pub fn tick(&mut self) {
        for e in &mut self.entries {
            e.timeout -= 1;
        }
        let before = self.entries.len();
        self.entries.retain(|e| e.timeout > 0);
        self.changed |= self.entries.len() != before;
        self.last_update += 1;
    }

    pub fn should_advertise(&self) -> bool {
        self.changed || self.last_update > 80
    }

    pub fn receive_port_info(&mut self, filter: &str, connection: Pos) {
        self.insert(Entry {
            port: filter.to_owned(),
            distance: if filter == "*" { 1000 } else { 0 },
            next: connection,
            timeout: PORT_ENTRY_TIMEOUT,
            end_of_route: true,
        });
    }

    /// `getExitFor`: the chain towards the nearest port taking `item`, or zero (stay looping).
    pub fn exit_for(&self, item: &Compound) -> Pos {
        let address = item_address(item);
        for e in &self.entries {
            if crate::packages::boxes::package::match_address(&address, &e.port) {
                return e.next;
            }
        }
        [0, 0, 0]
    }

    /// `advertiseTo`: what this table tells the conveyor at `connection`.
    pub fn advertise_to(&self, connection: Pos, other: &mut RoutingTable) {
        let back = neg(connection);
        for e in &self.entries {
            if e.end_of_route || connection != e.next {
                other.insert(Entry {
                    port: e.port.clone(),
                    distance: e.distance + 1,
                    next: back,
                    timeout: ENTRY_TIMEOUT,
                    end_of_route: false,
                });
            }
        }
        other.entries.retain(|e| !(e.timeout < ENTRY_TIMEOUT && !e.end_of_route && back == e.next));
    }

    fn insert(&mut self, entry: Entry) {
        let mut target = 0;
        for i in 0..self.entries.len() {
            let other = &mut self.entries[i];
            if other.distance > entry.distance {
                break;
            }
            if other.port == entry.port {
                if other.distance == entry.distance && other.next == entry.next {
                    other.timeout = ENTRY_TIMEOUT;
                }
                return;
            }
            target = i + 1;
        }
        self.entries.insert(target, entry);
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_ten_blocks_east_leaves_the_wheel_35_degrees_before_east() {
        let s = stats([0, 0, 0], [10, 0, 0], false);
        assert!((s.tangent - 55.0).abs() < 1e-3, "{}", s.tangent);
        // Both ends 1.25 from their wheels' axes, 0.375 up.
        assert!((s.start[1] - 0.375).abs() < 1e-9);
        let r = ((s.start[0] - 0.5).powi(2) + (s.start[2] - 0.5).powi(2)).sqrt();
        assert!((r - 1.25).abs() < 1e-4);
        // The chain runs parallel to the line between the wheels.
        assert!((s.end[2] - s.start[2]).abs() < 1e-4, "{:?}", s);
        // Both ends sit 1.25·sin 55° towards each other: 10 - 2.5·0.81915 = 7.9521.
        assert!((s.length - 7.9521).abs() < 1e-3, "{}", s.length);
    }

    #[test]
    fn chain_costs_one_per_two_and_a_half_blocks() {
        assert_eq!(chain_cost([10, 0, 0]), 4);
        assert_eq!(chain_cost([3, 0, 0]), 1);
        assert_eq!(chain_cost([1, 0, 0]), 1);
    }

    #[test]
    fn connections_need_room_and_a_gentle_slope() {
        assert_eq!(connection_problem([0, 0, 0], [10, 0, 0]), None);
        assert_eq!(connection_problem([0, 0, 0], [2, 0, 0]), Some("chain_conveyor.too_close"));
        assert_eq!(connection_problem([0, 0, 0], [40, 0, 0]), Some("chain_conveyor.too_far"));
        assert_eq!(connection_problem([0, 0, 0], [3, 5, 0]), Some("chain_conveyor.too_steep"));
    }

    #[test]
    fn a_threshold_is_crossed_once_going_forwards() {
        assert!(loop_threshold_crossed(56.0, 54.0, 55.0, false));
        assert!(!loop_threshold_crossed(54.0, 52.0, 55.0, false));
        assert!(loop_threshold_crossed(54.0, 56.0, 55.0, true));
    }

    #[test]
    fn routes_are_learnt_from_neighbours() {
        let mut a = RoutingTable::default();
        a.receive_port_info("Base", [0, 0, 0]);
        let mut b = RoutingTable::default();
        a.advertise_to([10, 0, 0], &mut b);
        let mut item = Compound::new();
        let mut comps = Compound::new();
        comps.insert(crate::packages::boxes::package::ADDRESS.into(), Tag::String("Base".into()));
        item.insert("components".into(), Tag::Compound(comps));
        assert_eq!(b.exit_for(&item), [-10, 0, 0]);
        assert_eq!(a.exit_for(&item), [0, 0, 0]);
    }
}
