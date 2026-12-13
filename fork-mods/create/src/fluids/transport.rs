//! Pipes and pumps, as Create moves fluid through them in three layers:
//!
//! 1. Pressure (`PumpBlockEntity.distributePressureTo`): a turning pump searches the pipes on each
//!    side for endpoints (tanks, open ends, another pump pulling the other way) up to 16 pipes
//!    away and puts pressure on every pipe face on a path to one, inbound on its pulling side,
//!    outward on its pushing side, split between parallel branches.
//! 2. Flow (`PipeConnection.manageFlows`): a face with pressure starts a flow of the fluid its
//!    source offers (inbound) or that the pipe carries (outward); a flow creeps across the face at
//!    `1/32 + pressure/128 * 31/32` a tick and is complete at 1.
//! 3. Transfer (`FluidNetwork`): a complete inbound flow from an endpoint walks the complete
//!    outward flows to the endpoints they reach and moves `pressure/2` mB a tick from the source
//!    to them, split evenly.
//!
//! The pipes' state lives here between ticks, per level, and in each pipe's block entity data
//! for saves; it is all ticked once the level's block entities have.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{Compound, Direction, FluidStack, HostTransaction, LevelRef, ServerHost, Tag};

use super::pipes::{self, Transport};
use super::{
    DIRECTIONS, Pos, dir_index, dir_name, from_nbt, handler, offset, opposite, same, to_nbt,
};

/// `mechanicalPumpRange`.
pub const PUMP_RANGE: i32 = 16;
/// `FluidNetwork.CYCLES_PER_TICK`.
const CYCLES: usize = 16;

type Face = (Pos, Direction);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    WaitForPumps,
    FlipFlows,
    Idle,
}

/// `OpenEndedPipe`: its 1000 mB buffer and whether it last pulled.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct OpenEnd {
    pub buffer: Option<FluidStack>,
    pub was_pulling: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    OpenEnd(OpenEnd),
    Handler,
    OtherPipe,
    Blocked,
}

impl Source {
    fn is_endpoint(&self) -> bool {
        matches!(self, Source::OpenEnd(_) | Source::Handler)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub inbound: bool,
    pub fluid: FluidStack,
    pub progress: f32,
    pub complete: bool,
}

/// `FluidNetwork`.
#[derive(Clone, Debug)]
pub struct Network {
    start: Face,
    transfer_speed: u32,
    pause: i32,
    queued: Vec<Face>,
    frontier: Vec<Face>,
    visited: HashSet<Pos>,
    fluid: Option<FluidStack>,
    targets: Vec<Face>,
}

impl Network {
    fn new(start: Face) -> Network {
        let mut n = Network {
            start,
            transfer_speed: 1,
            pause: 0,
            queued: Vec::new(),
            frontier: Vec::new(),
            visited: HashSet::new(),
            fluid: None,
            targets: Vec::new(),
        };
        n.reset();
        n
    }
    fn reset(&mut self) {
        self.frontier.clear();
        self.visited.clear();
        self.targets.clear();
        self.queued.clear();
        self.fluid = None;
        self.queued.push(self.start);
        self.pause = 2;
    }
}

/// `PipeConnection`.
#[derive(Clone, Debug, Default)]
pub struct Conn {
    /// [inbound, outward].
    pub pressure: [f32; 2],
    pub source: Option<Source>,
    pub prev_source: Option<Source>,
    pub flow: Option<Flow>,
    pub network: Option<Network>,
}

impl Conn {
    fn has_pressure(&self) -> bool {
        self.pressure[0] != 0.0 || self.pressure[1] != 0.0
    }
    /// Positive when outward pressure wins.
    fn compare(&self) -> f32 {
        self.pressure[1] - self.pressure[0]
    }
    fn provided_fluid(&self) -> Option<FluidStack> {
        let f = self.flow.as_ref()?;
        (f.inbound && f.complete).then(|| f.fluid.clone())
    }
    fn outbound_fluid(&self) -> Option<FluidStack> {
        let f = self.flow.as_ref()?;
        (!f.inbound && f.complete).then(|| f.fluid.clone())
    }
    fn wipe(&mut self) {
        self.pressure = [0.0, 0.0];
        if self.source.is_some() {
            self.prev_source = self.source.take();
        }
        if let Some(n) = &mut self.network {
            n.reset();
        }
    }
    /// `flipFlowsIfPressureReversed`.
    fn flip_if_reversed(&mut self) -> bool {
        let single = self.compare() != 0.0 && (self.pressure[0] == 0.0 || self.pressure[1] == 0.0);
        let cmp = self.compare();
        let Some(flow) = &mut self.flow else {
            return false;
        };
        if !single || (cmp < 0.0) == flow.inbound {
            return false;
        }
        flow.inbound = !flow.inbound;
        if !flow.complete {
            self.flow = None;
        }
        true
    }
}

/// One fluid transport block's state.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub conns: [Option<Conn>; 6],
    pub phase: Phase,
    /// A pump's sides waiting to spread pressure: [back, front].
    pub sides_to_update: [bool; 2],
    /// The pump's speed last seen.
    pub speed: f32,
    pub seen: i64,
}

impl Node {
    fn from_transport(t: &Transport) -> Node {
        let mut n = Node::default();
        for d in DIRECTIONS {
            if t.open_at(d) {
                n.conns[dir_index(d)] = Some(Conn::default());
            }
        }
        n
    }
    fn conn(&self, d: Direction) -> Option<&Conn> {
        self.conns[dir_index(d)].as_ref()
    }
    fn conn_mut(&mut self, d: Direction) -> Option<&mut Conn> {
        self.conns[dir_index(d)].as_mut()
    }
    fn has_any_pressure(&self) -> bool {
        self.conns.iter().flatten().any(Conn::has_pressure)
    }
}

/// The pipes of each level.
#[derive(Default)]
pub struct Fluids {
    levels: Mutex<BTreeMap<String, HashMap<Pos, Node>>>,
    /// Pipes whose block changed: their connections and their network are looked at again.
    changed: Mutex<BTreeMap<String, Vec<Pos>>>,
    /// Each level's game time at its last tick: a frozen level (`/tick freeze`) runs its
    /// post-tick without its time or block entities moving, and pipes wait with them.
    last: Mutex<BTreeMap<String, i64>>,
}

impl Fluids {
    /// A pipe or pump changed at `pos` (placed, removed, its neighbour changed).
    pub fn changed(&self, dimension: &str, pos: Pos) {
        self.changed
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .push(pos);
    }

    /// The block entity tick of a pipe or pump: a pipe seen for the first time is read from
    /// `nbt`; its state is written back into `nbt` when it changed. True when it changed.
    pub fn sync(
        &self,
        dimension: &str,
        time: i64,
        pos: Pos,
        host: &dyn mod_api::Host,
        nbt: &mut Compound,
    ) -> bool {
        let mut levels = self.levels.lock().unwrap();
        let nodes = levels.entry(dimension.to_owned()).or_default();
        let node = nodes.entry(pos).or_insert_with(|| load(host, nbt));
        node.seen = time;
        let mut out = nbt.clone();
        save(host, node, &mut out);
        if out != *nbt {
            *nbt = out;
            true
        } else {
            false
        }
    }

    /// What clients draw: each face's flow.
    pub fn flows(&self, dimension: &str, pos: Pos) -> Vec<(Direction, Flow)> {
        let levels = self.levels.lock().unwrap();
        let Some(node) = levels.get(dimension).and_then(|n| n.get(&pos)) else {
            return Vec::new();
        };
        DIRECTIONS
            .into_iter()
            .filter_map(|d| Some((d, node.conn(d)?.flow.clone()?)))
            .collect()
    }

    /// Ticks the pipes of `level` once its block entities have.
    pub fn tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let dim = level.dimension_id().to_owned();
        let time = level.game_time(&*host).unwrap_or(0);
        if self.last.lock().unwrap().insert(dim.clone(), time) == Some(time) {
            return;
        }
        let mut nodes = self.levels.lock().unwrap().remove(&dim).unwrap_or_default();
        // What didn't tick this tick is unloaded.
        nodes.retain(|_, n| n.seen >= time - 1);
        let changed = self
            .changed
            .lock()
            .unwrap()
            .remove(&dim)
            .unwrap_or_default();
        let mut w = World { host, level, nodes };
        for pos in changed {
            w.block_changed(pos);
        }
        let mut order: Vec<Pos> = w.nodes.keys().copied().collect();
        order.sort();
        for pos in order {
            w.tick_node(pos);
        }
        let World { nodes, .. } = w;
        self.levels.lock().unwrap().insert(dim, nodes);
    }
}

fn load(host: &dyn mod_api::Host, nbt: &Compound) -> Node {
    let mut n = Node::default();
    for d in DIRECTIONS {
        let Some(Tag::Compound(c)) = nbt.get(&dir_name(d).into()) else {
            continue;
        };
        let mut conn = Conn::default();
        if let Some(Tag::List(p)) = c.get(&"Pressure".into())
            && let (Some(Tag::Float(a)), Some(Tag::Float(b))) = (p.first(), p.get(1))
        {
            conn.pressure = [f32::from_bits(*a), f32::from_bits(*b)];
        }
        if let Some(Tag::Compound(o)) = c.get(&"OpenEnd".into()) {
            conn.source = Some(Source::OpenEnd(OpenEnd {
                buffer: from_nbt(host, o.get(&"Fluid".into())),
                was_pulling: crate::kinetics::world::get_bool(o, "Pulling"),
            }));
        }
        if let Some(Tag::Compound(f)) = c.get(&"Flow".into())
            && let Some(fluid) = from_nbt(host, f.get(&"Fluid".into()))
        {
            let progress = match f.get(&"Progress".into()) {
                Some(Tag::Float(v)) => Some(f32::from_bits(*v)),
                _ => None,
            };
            conn.flow = Some(Flow {
                inbound: crate::kinetics::world::get_bool(f, "In"),
                fluid,
                progress: progress.unwrap_or(1.0),
                complete: progress.is_none(),
            });
        }
        n.conns[dir_index(d)] = Some(conn);
    }
    n.phase = Phase::Idle;
    n.speed = crate::kinetics::world::get_f32(nbt, "PumpSpeed");
    n
}

fn save(host: &dyn mod_api::Host, n: &Node, nbt: &mut Compound) {
    for d in DIRECTIONS {
        let key = dir_name(d);
        let Some(conn) = n.conn(d) else {
            nbt.remove(&key.into());
            continue;
        };
        let mut c = Compound::new();
        if conn.has_pressure() {
            c.insert(
                "Pressure".into(),
                Tag::List(vec![
                    Tag::Float(conn.pressure[0].to_bits()),
                    Tag::Float(conn.pressure[1].to_bits()),
                ]),
            );
        }
        if let Some(Source::OpenEnd(o)) = &conn.source {
            let mut oc = Compound::new();
            if let Some(b) = &o.buffer {
                oc.insert("Fluid".into(), to_nbt(host, b));
            }
            oc.insert(
                "Pulling".into(),
                crate::kinetics::world::bool_tag(o.was_pulling),
            );
            c.insert("OpenEnd".into(), Tag::Compound(oc));
        }
        if let Some(f) = &conn.flow {
            let mut fc = Compound::new();
            fc.insert("Fluid".into(), to_nbt(host, &f.fluid));
            fc.insert("In".into(), crate::kinetics::world::bool_tag(f.inbound));
            if !f.complete {
                fc.insert("Progress".into(), Tag::Float(f.progress.to_bits()));
            }
            c.insert("Flow".into(), Tag::Compound(fc));
        }
        nbt.insert(key.into(), Tag::Compound(c));
    }
    nbt.insert("PumpSpeed".into(), crate::kinetics::world::f32_tag(n.speed));
}

/// Where a flow source's fluid comes from, as `FlowSource.provideHandler` gives it.
enum Endpoint {
    Cap(handler::Handler),
    Open(Face),
}

struct World<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    nodes: HashMap<Pos, Node>,
}

impl World<'_> {
    fn transport(&self, pos: Pos) -> Option<Transport> {
        pipes::transport_at(&*self.host, self.level, pos)
    }

    /// `FluidPropagator.getPipe`: the node at `pos`, made from its block if it has none yet.
    fn node(&mut self, pos: Pos) -> Option<&mut Node> {
        if !self.nodes.contains_key(&pos) {
            let t = self.transport(pos)?;
            self.host.block_entity(self.level, pos)?;
            let mut n = Node::from_transport(&t);
            n.seen = self.level.game_time(&*self.host).unwrap_or(0);
            self.nodes.insert(pos, n);
        }
        self.nodes.get_mut(&pos)
    }

    fn conn(&self, face: Face) -> Option<&Conn> {
        self.nodes.get(&face.0)?.conn(face.1)
    }

    fn conn_mut(&mut self, face: Face) -> Option<&mut Conn> {
        self.nodes.get_mut(&face.0)?.conn_mut(face.1)
    }

    fn pump_speed(&self, pos: Pos) -> f32 {
        crate::kinetics::world::block_data(&*self.host, self.level, pos).map_or(0.0, |d| {
            crate::kinetics::world::get_f32(&d, crate::kinetics::world::SPEED)
        })
    }

    /// A block changed at `pos`: a fluid pipe takes its connections again, and the pipes it
    /// joins lose their pressure for the pumps to spread it again (`FluidPipeBlock.onPlace`,
    /// `onRemove`, `neighborChanged`: `propagateChangedPipe`).
    fn block_changed(&mut self, pos: Pos) {
        pipes::refresh_pipe(self.host, self.level, pos);
        match self.transport(pos) {
            Some(t) => {
                // The node follows the block's connections.
                if let Some(node) = self.nodes.get_mut(&pos) {
                    for d in DIRECTIONS {
                        let i = dir_index(d);
                        if !t.open_at(d) {
                            node.conns[i] = None;
                        } else if node.conns[i].is_none() {
                            node.conns[i] = Some(Conn::default());
                        }
                    }
                }
                self.propagate_changed_pipe(pos);
                if t.pump.is_some() {
                    self.update_pressure_change(pos);
                }
            }
            None => {
                self.nodes.remove(&pos);
                for d in DIRECTIONS {
                    let n = offset(pos, d);
                    if self.transport(n).is_some() {
                        self.propagate_changed_pipe(n);
                    }
                }
            }
        }
        for d in DIRECTIONS {
            let n = offset(pos, d);
            if self.transport(n).is_some_and(|t| t.pipe)
                && pipes::refresh_pipe(self.host, self.level, n)
            {
                self.propagate_changed_pipe(n);
            }
        }
    }

    /// `FluidTransportBehaviour.wipePressure`.
    fn wipe(&mut self, pos: Pos) {
        let Some(t) = self.transport(pos) else {
            return;
        };
        let Some(node) = self.node(pos) else {
            return;
        };
        for d in DIRECTIONS {
            let i = dir_index(d);
            if !t.open_at(d) {
                node.conns[i] = None;
            } else if node.conns[i].is_none() {
                node.conns[i] = Some(Conn::default());
            }
        }
        node.phase = Phase::WaitForPumps;
        for c in node.conns.iter_mut().flatten() {
            c.wipe();
        }
    }

    /// `FluidPropagator.propagateChangedPipe`.
    fn propagate_changed_pipe(&mut self, start: Pos) {
        let mut frontier: Vec<(i32, Pos)> = vec![(0, start)];
        let mut visited = HashSet::new();
        let mut pumps: Vec<(Pos, Direction)> = Vec::new();
        while !frontier.is_empty() {
            let (distance, pos) = frontier.remove(0);
            if !visited.insert(pos) {
                continue;
            }
            let Some(t) = self.transport(pos) else {
                continue;
            };
            if self.node(pos).is_none() {
                continue;
            }
            self.wipe(pos);
            for d in t.connections().collect::<Vec<_>>() {
                let target = offset(pos, d);
                if !self.level.is_loaded(&*self.host, target) {
                    continue;
                }
                let Some(tt) = self.transport(target) else {
                    continue;
                };
                if let Some(f) = tt.pump {
                    if super::axis_of(f) == super::axis_of(d)
                        && !pumps.contains(&(target, opposite(d)))
                    {
                        pumps.push((target, opposite(d)));
                    }
                    continue;
                }
                if visited.contains(&target) {
                    continue;
                }
                let pressured = self.nodes.get(&target).is_some_and(Node::has_any_pressure);
                if distance >= PUMP_RANGE && !pressured {
                    continue;
                }
                if tt.open_at(opposite(d)) {
                    frontier.push((distance + 1, target));
                }
            }
        }
        for (pump, side) in pumps {
            self.update_pipes_on_side(pump, side);
        }
    }

    /// `PumpBlockEntity.updatePipesOnSide`.
    fn update_pipes_on_side(&mut self, pump: Pos, side: Direction) {
        let Some(facing) = self.transport(pump).and_then(|t| t.pump) else {
            return;
        };
        if super::axis_of(facing) != super::axis_of(side) {
            return;
        }
        if let Some(n) = self.node(pump) {
            n.sides_to_update[(side == facing) as usize] = true;
        }
        self.wipe(pump);
    }

    /// `PumpBlockEntity.updatePressureChange`.
    fn update_pressure_change(&mut self, pump: Pos) {
        let Some(facing) = self.transport(pump).and_then(|t| t.pump) else {
            return;
        };
        for side in [facing, opposite(facing)] {
            let n = offset(pump, side);
            if self.transport(n).is_some() {
                self.propagate_changed_pipe(n);
            }
        }
        self.wipe(pump);
        if let Some(n) = self.node(pump) {
            n.sides_to_update = [true, true];
        }
    }

    fn tick_node(&mut self, pos: Pos) {
        let Some(t) = self.transport(pos) else {
            self.nodes.remove(&pos);
            return;
        };
        if let Some(facing) = t.pump {
            // `onSpeedChanged`: a pump whose speed changed spreads its pressure again.
            let speed = self.pump_speed(pos);
            let old = self.nodes.get(&pos).map_or(0.0, |n| n.speed);
            if old.abs() != speed.abs() {
                if let Some(n) = self.nodes.get_mut(&pos) {
                    n.speed = speed;
                }
                self.update_pressure_change(pos);
            } else if let Some(n) = self.nodes.get_mut(&pos) {
                n.speed = speed;
            }
            self.tick_transport(pos, &t);
            // `PumpFluidTransferBehaviour.tick`: its own faces hold its speed as pressure.
            if let Some(n) = self.nodes.get_mut(&pos) {
                for d in DIRECTIONS {
                    let pull = d != facing;
                    if let Some(c) = n.conn_mut(d) {
                        let i = if pull { 0 } else { 1 };
                        c.pressure[i] = speed.abs();
                        c.pressure[1 - i] = 0.0;
                    }
                }
            }
            let sides = self
                .nodes
                .get(&pos)
                .map_or([false; 2], |n| n.sides_to_update);
            for front in [false, true] {
                if !sides[front as usize] {
                    continue;
                }
                if let Some(n) = self.nodes.get_mut(&pos) {
                    n.sides_to_update[front as usize] = false;
                }
                let side = if front { facing } else { opposite(facing) };
                self.distribute_pressure(pos, facing, side, speed);
            }
            return;
        }
        self.tick_transport(pos, &t);
    }

    /// `PumpBlockEntity.hasReachedValidEndpoint`.
    fn valid_endpoint(&mut self, face: Face, pull: bool) -> bool {
        let (pos, side) = face;
        let npos = offset(pos, side);
        if let Some(t) = self.transport(npos) {
            if let Some(f) = t.pump
                && super::axis_of(f) == super::axis_of(side)
            {
                // Facing a pump: an endpoint when it pulls the other way.
                let other_pulls = opposite(side) != f;
                return other_pulls != pull;
            }
            if t.open_at(opposite(side)) {
                return false;
            }
        }
        if self.host.block_entity(self.level, npos).is_some()
            && handler::at(self.host, self.level, npos, Some(opposite(side))).is_some()
        {
            return true;
        }
        pipes::is_open_end(self.host, self.level, pos, side)
    }

    /// `PumpBlockEntity.distributePressureTo`.
    fn distribute_pressure(&mut self, pump: Pos, facing: Direction, side: Direction, speed: f32) {
        if speed == 0.0 {
            return;
        }
        let start: Face = (pump, side);
        let pull = side != facing;
        let mut targets: HashSet<Face> = HashSet::new();
        let mut graph: HashMap<Pos, (i32, HashMap<Direction, bool>)> = HashMap::new();
        if !pull {
            self.reset_affected_networks(pump, opposite(side));
        }
        if !self.valid_endpoint(start, pull) {
            graph
                .entry(pump)
                .or_insert((0, HashMap::new()))
                .1
                .insert(side, pull);
            let first = offset(pump, side);
            graph
                .entry(first)
                .or_insert((1, HashMap::new()))
                .1
                .insert(opposite(side), !pull);
            let mut frontier: Vec<(i32, Pos)> = vec![(1, first)];
            let mut visited: HashSet<Pos> = HashSet::new();
            while !frontier.is_empty() {
                let (distance, pos) = frontier.remove(0);
                if !self.level.is_loaded(&*self.host, pos) || !visited.insert(pos) {
                    continue;
                }
                let Some(t) = self.transport(pos) else {
                    continue;
                };
                if self.node(pos).is_none() {
                    continue;
                }
                for face in t.connections().collect::<Vec<_>>() {
                    let here: Face = (pos, face);
                    let connected = offset(pos, face);
                    if !self.level.is_loaded(&*self.host, connected) {
                        continue;
                    }
                    // `isEquivalent(start)`: the same face seen from either side.
                    if here == start || (connected == pump && opposite(face) == side) {
                        continue;
                    }
                    if self.valid_endpoint(here, pull) {
                        graph
                            .entry(pos)
                            .or_insert((distance, HashMap::new()))
                            .1
                            .insert(face, pull);
                        targets.insert(here);
                        continue;
                    }
                    let Some(next) = self.transport(connected) else {
                        continue;
                    };
                    if self.node(connected).is_none()
                        || next.pump.is_some()
                        || visited.contains(&connected)
                    {
                        continue;
                    }
                    if distance + 1 >= PUMP_RANGE {
                        graph
                            .entry(pos)
                            .or_insert((distance, HashMap::new()))
                            .1
                            .insert(face, pull);
                        targets.insert(here);
                        continue;
                    }
                    graph
                        .entry(pos)
                        .or_insert((distance, HashMap::new()))
                        .1
                        .insert(face, pull);
                    graph
                        .entry(connected)
                        .or_insert((distance + 1, HashMap::new()))
                        .1
                        .insert(opposite(face), !pull);
                    frontier.push((distance + 1, connected));
                }
            }
        }
        let mut valid: BTreeMap<i32, HashSet<Face>> = BTreeMap::new();
        search(
            &graph,
            &targets,
            &mut valid,
            (pump, opposite(side)),
            pull,
            &mut HashSet::new(),
        );
        let pressure = speed.abs();
        for set in valid.values() {
            let branches = (set.len().max(2) - 1) as f32;
            for &(p, s) in set {
                if p == pump {
                    continue;
                }
                let Some(inbound) = graph.get(&p).and_then(|g| g.1.get(&s)).copied() else {
                    continue;
                };
                if let Some(c) = self.conn_mut((p, s)) {
                    c.pressure[if inbound { 0 } else { 1 }] += pressure / branches;
                }
            }
        }
    }

    /// `FluidPropagator.resetAffectedFluidNetworks`.
    fn reset_affected_networks(&mut self, start: Pos, side: Direction) {
        let mut frontier = vec![start];
        let mut visited = HashSet::new();
        while !frontier.is_empty() {
            let pos = frontier.remove(0);
            if !visited.insert(pos) {
                continue;
            }
            let Some(node) = self.nodes.get_mut(&pos) else {
                continue;
            };
            for d in DIRECTIONS {
                if pos == start && d != side {
                    continue;
                }
                let target = offset(pos, d);
                if visited.contains(&target) {
                    continue;
                }
                let Some(c) = node.conn_mut(d) else { continue };
                let Some(f) = &c.flow else { continue };
                if !f.inbound {
                    continue;
                }
                if let Some(n) = &mut c.network {
                    n.reset();
                }
                frontier.push(target);
            }
        }
    }

    /// `PipeConnection.determineSource`.
    fn determine_source(&mut self, face: Face) -> bool {
        let (pos, side) = face;
        let npos = offset(pos, side);
        if !self.level.is_loaded(&*self.host, npos) {
            return false;
        }
        let source = if pipes::is_open_end(self.host, self.level, pos, side) {
            match self.conn(face).and_then(|c| c.prev_source.clone()) {
                Some(s @ Source::OpenEnd(_)) => s,
                _ => Source::OpenEnd(OpenEnd::default()),
            }
        } else if pipes::has_fluid_capability(self.host, self.level, npos, opposite(side)) {
            Source::Handler
        } else if self.transport(npos).is_some() {
            Source::OtherPipe
        } else {
            Source::Blocked
        };
        if let Some(c) = self.conn_mut(face) {
            c.source = Some(source);
        }
        true
    }

    fn endpoint_of(&mut self, face: Face) -> Option<Endpoint> {
        match self.conn(face)?.source.as_ref()? {
            Source::Handler => {
                let npos = offset(face.0, face.1);
                handler::at(self.host, self.level, npos, Some(opposite(face.1))).map(Endpoint::Cap)
            }
            Source::OpenEnd(_) => Some(Endpoint::Open(face)),
            _ => None,
        }
    }

    /// `FlowSource.provideFluid`: what the source offers, a millibucket of it, when the pipe
    /// would take it (`canPullFluidFrom`).
    fn provide_fluid(&mut self, face: Face, can_pull: bool, smart: bool) -> Option<FluidStack> {
        if !can_pull {
            return None;
        }
        let source = self.conn(face)?.source.clone()?;
        let fluid = match source {
            Source::OtherPipe => {
                let other = (offset(face.0, face.1), opposite(face.1));
                self.conn(other).and_then(Conn::outbound_fluid)
            }
            Source::Blocked => None,
            Source::Handler | Source::OpenEnd(_) => {
                let ep = self.endpoint_of(face)?;
                self.ep_drain_any(&ep, 1, true)
            }
        };
        let fluid = fluid?;
        if smart
            && let Some(filter) = crate::logistics::filter::of(self.host, self.level, face.0)
            && !crate::logistics::filter::test_fluid(self.host, &filter, &fluid)
        {
            return None;
        }
        Some(fluid)
    }

    /// `FluidTransportBehaviour.tick`.
    fn tick_transport(&mut self, pos: Pos, t: &Transport) {
        let Some(node) = self.nodes.get_mut(&pos) else {
            return;
        };
        if node.phase == Phase::WaitForPumps {
            node.phase = Phase::FlipFlows;
            return;
        }
        let sides: Vec<Direction> = DIRECTIONS
            .into_iter()
            .filter(|d| node.conn(*d).is_some())
            .collect();
        for &d in &sides {
            if let Some(c) = self.conn_mut((pos, d)) {
                c.flip_if_reversed();
            }
            if self.conn((pos, d)).is_some_and(|c| c.source.is_none()) {
                self.determine_source((pos, d));
            }
        }
        if let Some(node) = self.nodes.get_mut(&pos)
            && node.phase == Phase::FlipFlows
        {
            node.phase = Phase::Idle;
            return;
        }
        let mut available: Option<FluidStack> = None;
        let mut single: Option<Direction> = None;
        for &d in &sides {
            let Some(f) = self.conn((pos, d)).and_then(Conn::provided_fluid) else {
                continue;
            };
            match &available {
                None => {
                    single = Some(d);
                    available = Some(f);
                }
                Some(a) if same(a, &f) => {
                    single = None;
                    available = Some(f);
                }
                Some(a) => {
                    let a = super::fluid_id(self.host, a);
                    let b = super::fluid_id(self.host, &f);
                    let _ = self.level.destroy_block(self.host, pos, true, None, false);
                    if matches!(
                        (a.as_deref(), b.as_deref()),
                        (Some("minecraft:water"), Some("minecraft:lava"))
                            | (Some("minecraft:lava"), Some("minecraft:water"))
                    ) {
                        super::open_end::set(self.host, self.level, pos, "minecraft:cobblestone");
                    }
                    self.nodes.remove(&pos);
                    return;
                }
            }
        }
        let can_pull = t.valve != Some(false);
        for &d in &sides {
            let internal = if single != Some(d) {
                available.clone()
            } else {
                None
            };
            self.manage_flows((pos, d), internal, can_pull, t.smart);
        }
        for &d in &sides {
            if let Some(c) = self.conn_mut((pos, d))
                && let Some(flow) = &mut c.flow
            {
                let p = c.pressure[if flow.inbound { 0 } else { 1 }];
                let speed = 1.0 / 32.0 + (p / 128.0).clamp(0.0, 1.0) * 31.0 / 32.0;
                flow.progress = (flow.progress + speed).min(1.0);
                if flow.progress >= 1.0 {
                    flow.complete = true;
                }
            }
            let pour = self.conn((pos, d)).and_then(|c| c.flow.as_ref().filter(|_| matches!(c.source, Some(Source::OpenEnd(_)))).map(|f| (f.fluid.clone(), f.inbound)));
            crate::fx::machines::pipe_tick(self.host, self.level, pos, super::offset(pos, d), pour);
        }
    }

    /// `PipeConnection.manageFlows`.
    fn manage_flows(&mut self, face: Face, internal: Option<FluidStack>, can_pull: bool, smart: bool) {
        let retained = self.conn_mut(face).and_then(|c| c.network.take());
        if self.conn(face).is_some_and(|c| c.source.is_none()) && !self.determine_source(face) {
            return;
        }
        let Some(c) = self.conn(face) else { return };
        if c.flow.is_none() {
            if !c.has_pressure() {
                return;
            }
            let prioritize_inbound = c.compare() < 0.0;
            let pressure = c.pressure;
            for first in [true, false] {
                let inbound = prioritize_inbound == first;
                if pressure[if inbound { 0 } else { 1 }] == 0.0 {
                    continue;
                }
                let fluid = if inbound {
                    self.provide_fluid(face, can_pull, smart)
                } else {
                    internal.clone()
                };
                if let Some(fluid) = fluid {
                    if let Some(c) = self.conn_mut(face) {
                        c.flow = Some(Flow {
                            inbound,
                            fluid,
                            progress: 0.0,
                            complete: false,
                        });
                    }
                    return;
                }
            }
            return;
        }
        let flow = c.flow.clone().unwrap();
        let has_pressure = c.has_pressure();
        let cmp = c.compare();
        let provided = if flow.inbound {
            self.provide_fluid(face, can_pull, smart)
        } else {
            internal.clone()
        };
        let keeps = has_pressure && provided.as_ref().is_some_and(|p| same(p, &flow.fluid));
        if !keeps {
            if let Some(c) = self.conn_mut(face) {
                c.flow = None;
            }
            return;
        }
        if flow.inbound != (cmp < 0.0) {
            let inbound = !flow.inbound;
            let fluid = if inbound {
                self.provide_fluid(face, can_pull, smart)
            } else {
                internal.clone()
            };
            if let Some(fluid) = fluid {
                self.reset_affected_networks(face.0, face.1);
                if let Some(c) = self.conn_mut(face) {
                    c.flow = Some(Flow {
                        inbound,
                        fluid,
                        progress: 0.0,
                        complete: false,
                    });
                }
                return;
            }
        }
        let endpoint = self
            .conn(face)
            .and_then(|c| c.source.as_ref())
            .is_some_and(Source::is_endpoint);
        if !endpoint || !flow.inbound {
            return;
        }
        let mut network = retained.unwrap_or_else(|| Network::new(face));
        self.tick_network(&mut network);
        if let Some(c) = self.conn_mut(face) {
            c.network = Some(network);
        }
    }

    /// `FluidNetwork.tick`.
    fn tick_network(&mut self, net: &mut Network) {
        if net.pause > 0 {
            net.pause -= 1;
            return;
        }
        for _ in 0..CYCLES {
            let mut more = false;
            for face in std::mem::take(&mut net.queued) {
                if !self.level.is_loaded(&*self.host, face.0) {
                    net.queued.push(face);
                    continue;
                }
                if let Some(c) = self.conn(face) {
                    if face == net.start {
                        net.transfer_speed = ((c.pressure[0] / 2.0) as u32).max(1);
                    }
                    if !net.frontier.contains(&face) {
                        net.frontier.push(face);
                    }
                }
            }
            let mut keep = Vec::new();
            for face in std::mem::take(&mut net.frontier) {
                let Some(c) = self.conn(face).cloned() else {
                    keep.push(face);
                    continue;
                };
                let Some(flow) = &c.flow else {
                    keep.push(face);
                    continue;
                };
                if net.fluid.as_ref().is_some_and(|f| !same(&flow.fluid, f)) {
                    continue;
                }
                if !flow.inbound {
                    if c.compare() < 0.0 {
                        keep.push(face);
                    }
                    continue;
                }
                if !flow.complete {
                    keep.push(face);
                    continue;
                }
                if net.fluid.is_none() {
                    net.fluid = Some(flow.fluid.clone());
                }
                let mut can_remove = true;
                for side in DIRECTIONS {
                    if side == face.1 {
                        continue;
                    }
                    let adj: Face = (face.0, side);
                    let Some(a) = self.conn(adj).cloned() else {
                        continue;
                    };
                    let Some(out) = &a.flow else {
                        if a.has_pressure() && a.pressure[1] > 0.0 {
                            can_remove = false;
                        }
                        continue;
                    };
                    if out.inbound {
                        if a.compare() > 0.0 {
                            can_remove = false;
                        }
                        continue;
                    }
                    if !out.complete {
                        can_remove = false;
                        continue;
                    }
                    if a.source.is_none() && !self.determine_source(adj) {
                        can_remove = false;
                        continue;
                    }
                    if self
                        .conn(adj)
                        .and_then(|c| c.source.as_ref())
                        .is_some_and(Source::is_endpoint)
                    {
                        net.targets.push(adj);
                        continue;
                    }
                    let connected = offset(adj.0, adj.1);
                    if net.visited.insert(connected) {
                        net.queued.push((connected, opposite(side)));
                        more = true;
                    }
                }
                if !can_remove {
                    keep.push(face);
                }
            }
            net.frontier = keep;
            if !more {
                break;
            }
        }
        let Some(source) = self.endpoint_of(net.start) else {
            return;
        };
        if net.targets.is_empty() {
            return;
        }
        let Some(fluid) = net.fluid.clone() else {
            return;
        };
        let mut flow_speed = net.transfer_speed;
        let mut accumulated: HashMap<String, u32> = HashMap::new();
        for simulate in [true, false] {
            let mut transfer = None;
            for held in self.ep_contents(&source) {
                if same(&held, &fluid) {
                    transfer = self.ep_drain(&source, &held.with_amount(flow_speed), simulate);
                    break;
                }
            }
            if transfer.is_none() {
                transfer = self
                    .ep_drain_any(&source, flow_speed, simulate)
                    .filter(|g| same(g, &fluid));
            }
            let Some(mut transfer) = transfer else {
                return;
            };
            if simulate {
                flow_speed = transfer.amount;
            }
            let mut available: Vec<Face> = net.targets.clone();
            let mut rounds = 0;
            while !available.is_empty() && transfer.amount > 0 && rounds < 64 {
                rounds += 1;
                let n = available.len() as u32;
                let divided = transfer.amount / n;
                let mut remainder = transfer.amount % n;
                let mut kept = Vec::new();
                for target in available {
                    let mut to = divided;
                    if remainder > 0 {
                        to += 1;
                        remainder -= 1;
                    }
                    if transfer.amount == 0 {
                        kept.push(target);
                        continue;
                    }
                    let Some(ep) = self.endpoint_of(target) else {
                        continue;
                    };
                    let key = self.ep_key(&ep, target);
                    let mut asked = to;
                    if simulate {
                        asked += accumulated.get(&key).copied().unwrap_or(0);
                    }
                    let mut fill = self.ep_fill(&ep, &transfer.with_amount(asked), simulate);
                    if simulate {
                        accumulated.insert(key, fill);
                        fill = fill.saturating_sub(asked - to);
                    }
                    transfer.amount -= fill.min(transfer.amount);
                    if fill >= asked {
                        kept.push(target);
                    }
                }
                available = kept;
            }
            flow_speed -= transfer.amount.min(flow_speed);
        }
    }

    /// What tells two endpoints apart for `accumulatedFill`: a tank structure is one handler.
    fn ep_key(&self, ep: &Endpoint, face: Face) -> String {
        match ep {
            Endpoint::Open(f) => format!("open {:?} {:?}", f.0, f.1),
            Endpoint::Cap(_) => {
                let npos = offset(face.0, face.1);
                let at = super::tank::controller_of(&*self.host, self.level, npos)
                    .map_or(npos, |c| c.pos);
                format!("cap {at:?}")
            }
        }
    }

    fn ep_contents(&mut self, ep: &Endpoint) -> Vec<FluidStack> {
        match ep {
            Endpoint::Cap(h) => handler::contents(self.host, &**h)
                .into_iter()
                .flatten()
                .collect(),
            Endpoint::Open(face) => match self.conn(*face).and_then(|c| c.source.clone()) {
                Some(Source::OpenEnd(o)) => o.buffer.into_iter().collect(),
                _ => Vec::new(),
            },
        }
    }

    fn ep_drain(
        &mut self,
        ep: &Endpoint,
        stack: &FluidStack,
        simulate: bool,
    ) -> Option<FluidStack> {
        match ep {
            Endpoint::Cap(h) => handler::drain(self.host, &**h, stack, simulate),
            Endpoint::Open(face) => self.open_drain(*face, stack.amount, Some(stack), simulate),
        }
    }

    fn ep_drain_any(&mut self, ep: &Endpoint, max: u32, simulate: bool) -> Option<FluidStack> {
        match ep {
            Endpoint::Cap(h) => handler::drain_any(self.host, &**h, max, simulate),
            Endpoint::Open(face) => self.open_drain(*face, max, None, simulate),
        }
    }

    fn ep_fill(&mut self, ep: &Endpoint, stack: &FluidStack, simulate: bool) -> u32 {
        match ep {
            Endpoint::Cap(h) => handler::fill(self.host, &**h, stack, simulate),
            Endpoint::Open(face) => self.open_fill(*face, stack, simulate),
        }
    }

    fn open_end(&self, face: Face) -> Option<OpenEnd> {
        match self.conn(face)?.source.clone()? {
            Source::OpenEnd(o) => Some(o),
            _ => None,
        }
    }

    fn set_open_end(&mut self, face: Face, o: OpenEnd) {
        if let Some(c) = self.conn_mut(face) {
            c.source = Some(Source::OpenEnd(o));
        }
    }

    /// `OpenEndFluidHandler.drainInner`: from its buffer, else a source block (or a full
    /// cauldron, a full beehive) in front of the pipe.
    fn open_drain(
        &mut self,
        face: Face,
        amount: u32,
        filter: Option<&FluidStack>,
        simulate: bool,
    ) -> Option<FluidStack> {
        let mut o = self.open_end(face)?;
        if amount == 0 {
            return None;
        }
        let amount = amount.min(1000);
        if !o.was_pulling {
            o.was_pulling = true;
        }
        if let Some(b) = o.buffer.clone()
            && filter.is_none_or(|f| same(f, &b))
        {
            let took = amount.min(b.amount);
            if !simulate {
                o.buffer = (b.amount > took).then(|| b.with_amount(b.amount - took));
            }
            self.set_open_end(face, o);
            return Some(b.with_amount(took));
        }
        let out = offset(face.0, face.1);
        let drained = super::open_end::remove_from_space(self.host, self.level, out, simulate)?;
        if filter.is_some_and(|f| !same(f, &drained)) {
            self.set_open_end(face, o);
            return None;
        }
        let remainder = drained.amount.saturating_sub(amount);
        if !simulate && remainder > 0 {
            if o.buffer.as_ref().is_some_and(|b| !same(b, &drained)) {
                o.buffer = None;
            }
            let have = o.buffer.as_ref().map_or(0, |b| b.amount);
            o.buffer = Some(drained.with_amount((have + remainder).min(1000)));
        }
        self.set_open_end(face, o);
        Some(drained.with_amount(amount.min(drained.amount)))
    }

    /// `OpenEndFluidHandler.fill`: into its buffer, a source block placed in front once it
    /// holds a bucket (at once for a fluid with no block).
    fn open_fill(&mut self, face: Face, resource: &FluidStack, simulate: bool) -> u32 {
        let Some(mut o) = self.open_end(face) else {
            return 0;
        };
        let out = offset(face.0, face.1);
        if resource.amount == 0
            || !super::open_end::provide_to_space(self.host, self.level, out, resource, true)
        {
            return 0;
        }
        if o.buffer.as_ref().is_some_and(|b| !same(b, resource)) {
            o.buffer = None;
        }
        o.was_pulling = false;
        let before = o.buffer.clone();
        let have = before.as_ref().map_or(0, |b| b.amount);
        let fill = resource.amount.min(1000 - have);
        if simulate {
            return fill;
        }
        if fill > 0 {
            o.buffer = Some(resource.with_amount(have + fill));
        }
        let has_block = super::open_end::has_world_form(&*self.host, resource);
        let full = o.buffer.as_ref().is_some_and(|b| b.amount >= 1000);
        if (full || !has_block)
            && let Some(contained) = before.and(o.buffer.clone())
            && super::open_end::provide_to_space(self.host, self.level, out, &contained, false)
        {
            o.buffer = None;
        }
        self.set_open_end(face, o);
        fill
    }
}

/// `PumpBlockEntity.searchForEndpointRecursively`.
fn search(
    graph: &HashMap<Pos, (i32, HashMap<Direction, bool>)>,
    targets: &HashSet<Face>,
    valid: &mut BTreeMap<i32, HashSet<Face>>,
    current: Face,
    pull: bool,
    stack: &mut HashSet<Pos>,
) -> bool {
    let (pos, from) = current;
    let Some((distance, map)) = graph.get(&pos) else {
        return false;
    };
    if !stack.insert(pos) {
        return false;
    }
    let mut any = false;
    for next in DIRECTIONS {
        if next == from {
            continue;
        }
        let Some(&dir_pull) = map.get(&next) else {
            continue;
        };
        let local: Face = (pos, next);
        if targets.contains(&local) {
            valid.entry(*distance).or_default().insert(local);
            any = true;
            continue;
        }
        if dir_pull != pull {
            continue;
        }
        if !search(
            graph,
            targets,
            valid,
            (offset(pos, next), opposite(next)),
            pull,
            stack,
        ) {
            continue;
        }
        valid.entry(*distance).or_default().insert(local);
        any = true;
    }
    stack.remove(&pos);
    if any {
        valid.entry(*distance).or_default().insert(current);
    }
    any
}

/// Runs `f` in a transaction that commits.
pub fn commit<T>(
    host: &mut dyn ServerHost,
    f: impl FnOnce(&mut dyn ServerHost, &mod_api::Transaction) -> T,
) -> T {
    match host.transaction(|h, tx| Ok::<T, T>(f(h, tx))) {
        Ok(v) | Err(v) => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::Direction as D;

    /// A pump at the origin pushing east through two pipes into a tank: every face on the way is
    /// on the path, the pump's own face too, at its distance (`searchForEndpointRecursively`).
    #[test]
    fn the_search_marks_the_faces_on_a_path_to_an_endpoint() {
        let mut graph: HashMap<Pos, (i32, HashMap<Direction, bool>)> = HashMap::new();
        graph.insert([0, 0, 0], (0, HashMap::from([(D::East, false)])));
        graph.insert(
            [1, 0, 0],
            (1, HashMap::from([(D::West, true), (D::East, false)])),
        );
        graph.insert(
            [2, 0, 0],
            (2, HashMap::from([(D::West, true), (D::East, false)])),
        );
        let targets = HashSet::from([([2, 0, 0], D::East)]);
        let mut valid = BTreeMap::new();
        let found = search(
            &graph,
            &targets,
            &mut valid,
            ([0, 0, 0], D::West),
            false,
            &mut HashSet::new(),
        );
        assert!(found);
        assert!(valid[&2].contains(&([2, 0, 0], D::East)));
        assert!(valid[&2].contains(&([2, 0, 0], D::West)));
        assert!(valid[&1].contains(&([1, 0, 0], D::East)));
        assert!(valid[&0].contains(&([0, 0, 0], D::East)));
    }

    /// A branch that ends nowhere is no path: none of its faces get pressure.
    #[test]
    fn a_dead_end_branch_gets_no_pressure() {
        let mut graph: HashMap<Pos, (i32, HashMap<Direction, bool>)> = HashMap::new();
        graph.insert([0, 0, 0], (0, HashMap::from([(D::East, false)])));
        graph.insert(
            [1, 0, 0],
            (
                1,
                HashMap::from([(D::West, true), (D::East, false), (D::Up, false)]),
            ),
        );
        graph.insert([1, 1, 0], (2, HashMap::from([(D::Down, true)])));
        let targets = HashSet::from([([1, 0, 0], D::East)]);
        let mut valid = BTreeMap::new();
        search(
            &graph,
            &targets,
            &mut valid,
            ([0, 0, 0], D::West),
            false,
            &mut HashSet::new(),
        );
        assert!(!valid.values().any(|s| s.contains(&([1, 0, 0], D::Up))));
        assert!(valid[&1].contains(&([1, 0, 0], D::East)));
    }
}
