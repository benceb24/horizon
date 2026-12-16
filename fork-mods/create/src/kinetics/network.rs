//! The kinetic network, solved from scratch for the blocks a change can reach.
//!
//! Create keeps a source pointer per block and patches the tree on each change
//! (`RotationPropagator.propagateNewSource` / `propagateMissingSource`). The port computes the
//! same outcome from the connected blocks in one pass, which needs no saved tree:
//!
//! - every generator turning (`getGeneratedSpeed() != 0`) is a source; the fastest goes first and
//!   its speed spreads through the connections (`getRotationSpeedModifier`), as a faster source
//!   overpowers a slower one's tree in Create;
//! - a slower source the spread reaches turning the same way joins that network (its capacity
//!   counts at its own speed, `getActualCapacityOf`); one turning the other way, a block reached
//!   at two different speeds (a gear loop that doesn't close), and a block over the maximum speed
//!   (256 rpm, `maxRotationSpeed`) break, as Create's `world.destroyBlock(pos, true)` does;
//! - each network's stress is `sum(impact * |speed|)` and its capacity
//!   `sum(capacity * |generated speed|)` (`KineticNetwork.calculateStress` and
//!   `calculateCapacity`); it is overstressed when stress exceeds capacity, and its blocks then
//!   stop (`KineticBlockEntity.getSpeed` answers 0).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::geometry::{Axis, Dir, NEIGHBOURHOOD, add, sub};
use super::kinds::{Desc, Generator, Split};

pub type Pos = [i32; 3];

/// Create's `maxRotationSpeed` default.
pub const MAX_SPEED: f32 = 256.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub desc: Desc,
    /// What the block generates now (0 for a block that generates nothing).
    pub generated: f32,
    /// A creative motor that follows the network it was placed into instead of driving it
    /// (`CreativeMotorBlockEntity.initialize` skips `updateGeneratedRotation` when it has a
    /// source and `generated <= theoretical`): it adds its capacity, not its speed.
    pub driven: bool,
    /// A rotation speed controller's set speed (`targetSpeed`, `ScrollValue`); 0 for other blocks.
    pub target: f32,
    /// A sequenced gearshift's own sequence context (`SequenceContext`, set by its running
    /// instruction); None for other blocks.
    pub sequence: Option<Seq>,
    /// A chain conveyor's chains (`Desc::links`): offsets to the conveyors they reach. A link
    /// turns the other conveyor 1:1 when it links back.
    pub links: [Option<Pos>; 4],
}

impl Node {
    /// Whether this node's chains reach `off` (and so turn the conveyor there).
    pub fn links_to(&self, off: Pos) -> bool {
        self.desc.links && self.links.contains(&Some(off))
    }
}

/// The offsets a node reaches: its neighbourhood, then its chains.
fn reach(node: &Node) -> impl Iterator<Item = Pos> + '_ {
    NEIGHBOURHOOD.into_iter().chain(node.links.iter().flatten().copied())
}

/// The modifier of a chain between two chain conveyors (1, both linking each other), if `off` is one.
fn chain_link(from: &Node, to: &Node, off: Pos) -> Option<f32> {
    (from.links_to(off) && to.links_to([-off[0], -off[1], -off[2]])).then_some(1.0)
}

/// `SequencedGearshiftBlockEntity.SequenceContext`: the running instruction's mode and its value
/// relative to the gearshift's speed, which spreads to the blocks it turns (`copySequenceContextFrom`).
/// `run` counts the gearshift's runs, so a repeated instruction reads as a new context.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seq {
    /// `SequencerInstructions` ordinal (0 TURN_ANGLE, 1 TURN_DISTANCE).
    pub mode: u8,
    pub value: f64,
    pub run: i32,
}

/// One network's totals.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    pub stress: f32,
    pub capacity: f32,
}

impl Totals {
    pub fn overstressed(&self) -> bool {
        self.stress > self.capacity
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// `getTheoreticalSpeed`: the speed the block's source gives it.
    pub speed: f32,
    /// The index of the block's network in `Solution::networks`, None when nothing turns it.
    pub network: Option<usize>,
    /// The face its rotation comes in through (`KineticBlockEntity.source`), for blocks that
    /// turn their faces differently (gearboxes, clutches, gearshifts).
    pub entry: Option<Dir>,
    /// The sequence context the block took from its source (`KineticBlockEntity.sequenceContext`).
    pub sequence: Option<Seq>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Solution {
    pub outcomes: BTreeMap<Pos, Outcome>,
    pub networks: Vec<Totals>,
    /// Blocks that break: an opposed source, a loop that doesn't close, too fast.
    pub breaks: BTreeSet<Pos>,
    /// Motors that follow their network (see [`Node::driven`]) after this solve.
    pub driven: BTreeSet<Pos>,
}

impl Solution {
    /// The speed a block shows: 0 when its network is overstressed (`getSpeed`).
    pub fn effective_speed(&self, pos: Pos) -> f32 {
        let Some(o) = self.outcomes.get(&pos) else {
            return 0.0;
        };
        match o.network {
            Some(n) if self.networks[n].overstressed() => 0.0,
            _ => o.speed,
        }
    }
}

/// `getAxisModifier`: how a block's face at `d` turns relative to the face `entry` its source is
/// on (1 for blocks that don't split rotation, and before a source is known).
pub fn axis_modifier(desc: &Desc, entry: Option<Dir>, d: Dir) -> f32 {
    let Some(source) = entry else { return 1.0 };
    match desc.split {
        Split::None => 1.0,
        Split::Gearbox => {
            if d.axis() == source.axis() {
                if d == source { 1.0 } else { -1.0 }
            } else if d.positive() == source.positive() {
                -1.0
            } else {
                1.0
            }
        }
        Split::Clutch { powered } => {
            if d != source && powered {
                0.0
            } else {
                1.0
            }
        }
        Split::Gearshift { powered } => {
            if d != source && powered {
                -1.0
            } else {
                1.0
            }
        }
        Split::Sequenced { modifier } => {
            if d != source {
                f32::from(modifier)
            } else {
                1.0
            }
        }
    }
}

/// How the connection from `from` to `to` (at offset `diff`) turns rotation, as
/// `RotationPropagator.getRotationSpeedModifier`; 0 for no connection. `from_entry` and
/// `to_entry` are the faces their sources are on.
pub fn modifier(
    from: &Desc,
    from_entry: Option<Dir>,
    to: &Desc,
    to_entry: Option<Dir>,
    diff: Pos,
) -> f32 {
    let unit = Dir::from_offset(diff);
    // Belt parts in a row turn together.
    if let (Some(a), Some(b)) = (from.belt, to.belt)
        && a == b
        && (diff == a || diff == [-a[0], -a[1], -a[2]])
    {
        return 1.0;
    }
    if let Some(d) = unit
        && from.has_shaft(d)
        && to.has_shaft(d.opposite())
    {
        let to_mod = axis_modifier(to, to_entry, d.opposite());
        if to_mod == 0.0 {
            return 0.0;
        }
        return axis_modifier(from, from_entry, d) / to_mod;
    }
    // `ChainDriveBlock.areBlocksConnected` between two chain drives, after the shafts.
    if let (Some(a), Some(b)) = (from.chain, to.chain) {
        let Some(d) = unit else { return 0.0 };
        if a.state.connection() != b.state.connection() || !a.state.reaches(d) {
            return 0.0;
        }
        return a.modifier / b.modifier;
    }
    // A powered gantry shaft and the carriage on it (`GantryShaftBlockEntity` and
    // `GantryCarriageBlockEntity.propagateRotationTo`).
    if let (Some(a), Some(b), Some(d)) = (from.gantry, to.gantry, unit) {
        use crate::kinetics::kinds::{Gantry, pinion_modifier};
        match (a, b) {
            (Gantry::Shaft { facing, powered: true }, Gantry::Carriage { facing: c }) if c == d => {
                return pinion_modifier(facing, c);
            }
            (Gantry::Carriage { facing: c }, Gantry::Shaft { facing, powered: true })
                if c == d.opposite() =>
            {
                return pinion_modifier(facing, c);
            }
            _ => {}
        }
    }
    // Large gear <-> large gear, on perpendicular axes, meshing diagonally.
    if from.is_large_cog() && to.is_large_cog() && from.axis != to.axis {
        let mut ok = true;
        for axis in Axis::ALL {
            let v = axis.choose(diff);
            if axis == from.axis || axis == to.axis {
                ok &= v != 0;
            } else {
                ok &= v == 0;
            }
        }
        if ok {
            let s = from.axis.choose(diff) > 0;
            let t = to.axis.choose(diff) > 0;
            return if s ^ t { -1.0 } else { 1.0 };
        }
    }
    // Large gear <-> small gear, side by side on the same axis.
    if from.is_large_cog() && to.is_small_cog() && large_to_small(from.axis, to.axis, diff) {
        return -2.0;
    }
    if to.is_large_cog() && from.is_small_cog() && large_to_small(to.axis, from.axis, diff) {
        return -0.5;
    }
    // Small gear <-> small gear.
    if let Some(d) = unit
        && from.is_small_cog()
        && to.is_small_cog()
        && d.axis() != from.axis
        && from.axis == to.axis
    {
        return -1.0;
    }
    0.0
}

fn large_to_small(large: Axis, small: Axis, diff: Pos) -> bool {
    if large != small || large.choose(diff) != 0 {
        return false;
    }
    Axis::ALL
        .into_iter()
        .filter(|a| *a != large)
        .all(|a| a.choose(diff).abs() == 1)
}

/// `RotationPropagator.isLargeCogToSpeedController`: a large cogwheel on a horizontal axis right
/// above a rotation speed controller lying across it (`diff` from the cog to the controller).
pub fn cog_to_controller(cog: &Desc, controller: &Desc, diff: Pos) -> bool {
    cog.is_large_cog()
        && controller.controller
        && diff == [0, -1, 0]
        && cog.axis != Axis::Y
        && controller.axis != cog.axis
}

/// What a speed controller edge conveys (`SpeedControllerBlockEntity.getConveyedSpeed`), from a
/// block turning at `speed` to its neighbour at `diff` that nothing turns yet: the controller's
/// set speed either way, nothing when it is set to 0 or the cog stands still. None when the two
/// aren't a cog and its controller.
fn controller_conveyed(from: &Node, speed: f32, to: &Node, diff: Pos) -> Option<f32> {
    if cog_to_controller(&from.desc, &to.desc, diff) {
        // `targetingController`: the controller takes its set speed from a turning cog.
        return Some(if speed == 0.0 { 0.0 } else { to.target });
    }
    if cog_to_controller(&to.desc, &from.desc, [-diff[0], -diff[1], -diff[2]]) {
        // The controller has a source (it turns): the cog turns at the set speed.
        return Some(from.target);
    }
    None
}

/// Whether two blocks touch through a connection, whichever way round and however split.
pub fn connected(a: &Desc, b: &Desc, diff: Pos) -> bool {
    let back = [-diff[0], -diff[1], -diff[2]];
    modifier(a, None, b, None, diff) != 0.0
        || modifier(b, None, a, None, back) != 0.0
        || cog_to_controller(a, b, diff)
        || cog_to_controller(b, a, back)
}

/// Solve the network(s) of `nodes`, which hold every block connected to them. `prefer` names the
/// blocks that just changed: when a break must happen between one of them and an older block,
/// the changed one breaks, as Create breaks the block being placed.
pub fn solve(nodes: &BTreeMap<Pos, Node>, prefer: &BTreeSet<Pos>) -> Solution {
    // A motor just placed that turns the same way as its network but faster takes the network
    // over (`propagateNewSource`: the faster conveyed speed overwrites the neighbours, and a motor
    // reached that way follows): solve again with it leading and the network's sources following.
    let mut lead = BTreeSet::new();
    let mut follow = BTreeSet::new();
    loop {
        match solve_once(nodes, prefer, &lead, &follow) {
            Ok(sol) => return sol,
            Err((src, others)) => {
                if !lead.insert(src) {
                    unreachable!("a leading source is never assigned before its own turn");
                }
                follow.extend(others.into_iter().filter(|p| !lead.contains(p)));
            }
        }
    }
}

type TakeOver = (Pos, Vec<Pos>);

fn solve_once(
    nodes: &BTreeMap<Pos, Node>,
    prefer: &BTreeSet<Pos>,
    lead: &BTreeSet<Pos>,
    follow: &BTreeSet<Pos>,
) -> Result<Solution, TakeOver> {
    let mut sol = Solution::default();
    // (speed, source face, network, sequence context)
    let mut assigned: BTreeMap<Pos, (f32, Option<Dir>, usize, Option<Seq>)> = BTreeMap::new();
    // A sequenced gearshift keeps its own context (`copySequenceContextFrom` does nothing);
    // any other block takes its source's.
    let own_or = |n: &Node, from: Option<Seq>| {
        if matches!(n.desc.split, Split::Sequenced { .. }) { n.sequence } else { from }
    };
    // A motor already driven, or just placed, waits for the other sources: Create attaches a
    // new block to the network around it before its own generation is considered.
    let defers = |p: &Pos, n: &Node| {
        !lead.contains(p)
            && (follow.contains(p)
                || n.driven
                || (prefer.contains(p) && matches!(n.desc.generator, Generator::Motor { .. })))
    };
    let mut sources: Vec<(Pos, f32, bool)> = nodes
        .iter()
        .filter(|(_, n)| n.generated != 0.0)
        .map(|(p, n)| (*p, n.generated, defers(p, n)))
        .collect();
    sources.sort_by(|a, b| {
        a.2.cmp(&b.2)
            .then(lead.contains(&b.0).cmp(&lead.contains(&a.0)))
            .then(b.1.abs().total_cmp(&a.1.abs()))
            .then(a.0.cmp(&b.0))
    });
    let mut network_sources: Vec<Vec<Pos>> = Vec::new();

    for (src, generated, deferred) in sources {
        if let Some(&(speed, _, net, _)) = assigned.get(&src) {
            if deferred && speed != 0.0 && generated <= speed {
                // Driven: it turns with the network and adds its capacity.
                sol.driven.insert(src);
                network_sources[net].push(src);
            } else if deferred
                && prefer.contains(&src)
                && !follow.contains(&src)
                && speed != 0.0
                && speed.signum() == generated.signum()
                && generated.abs() > speed.abs()
            {
                return Err((src, network_sources[net].clone()));
            } else if speed != 0.0 && speed.signum() != generated.signum() {
                sol.breaks.insert(src);
            } else {
                network_sources[net].push(src);
            }
            continue;
        }
        if generated.abs() > MAX_SPEED {
            sol.breaks.insert(src);
            continue;
        }
        let net = network_sources.len();
        network_sources.push(vec![src]);
        assigned.insert(src, (generated, None, net, own_or(&nodes[&src], None)));
        let mut queue = VecDeque::from([src]);
        while let Some(cur) = queue.pop_front() {
            let (speed, entry, _, seq) = assigned[&cur];
            let here = &nodes[&cur].desc;
            for off in reach(&nodes[&cur]) {
                let next = add(cur, off);
                let Some(there) = nodes.get(&next) else {
                    continue;
                };
                let link = chain_link(&nodes[&cur], there, off);
                let next_entry_if_new = Dir::from_offset(off).map(Dir::opposite);
                let conveyed = controller_conveyed(&nodes[&cur], speed, there, off);
                if let Some(&(their_speed, their_entry, their_net, _)) = assigned.get(&next) {
                    // A controller sets its cog's speed whatever turns the cog: no loop to check.
                    if their_net != net || conveyed.is_some() {
                        continue;
                    }
                    let m = link.unwrap_or_else(|| modifier(here, entry, &there.desc, their_entry, off));
                    if m == 0.0 {
                        continue;
                    }
                    let expected = speed * m;
                    let epsilon = their_speed.abs() / 65536.0 + 1e-4;
                    if (expected - their_speed).abs() > epsilon {
                        sol.breaks.insert(pick_break(cur, next, prefer));
                    }
                    continue;
                }
                let next_entry = if is_axis_connection(here, &there.desc, off) {
                    next_entry_if_new
                } else {
                    None
                };
                let new_speed = match (conveyed, link) {
                    (Some(v), _) => v,
                    (None, Some(m)) => speed * m,
                    (None, None) => speed * modifier(here, entry, &there.desc, next_entry, off),
                };
                if new_speed == 0.0 {
                    continue;
                }
                if new_speed.abs() > MAX_SPEED {
                    sol.breaks.insert(pick_break(cur, next, prefer));
                    continue;
                }
                assigned.insert(next, (new_speed, next_entry, net, own_or(there, seq)));
                queue.push_back(next);
            }
        }
    }

    let mut networks = vec![Totals::default(); network_sources.len()];
    for (pos, node) in nodes {
        let outcome = match assigned.get(pos) {
            Some(&(speed, entry, net, sequence)) => {
                networks[net].stress += node.desc.impact * speed.abs();
                Outcome {
                    speed,
                    network: Some(net),
                    entry,
                    sequence,
                }
            }
            None => Outcome::default(),
        };
        sol.outcomes.insert(*pos, outcome);
    }
    for (net, srcs) in network_sources.iter().enumerate() {
        for s in srcs {
            let n = &nodes[s];
            networks[net].capacity += n.desc.capacity * n.generated.abs();
        }
    }
    sol.networks = networks;
    Ok(sol)
}

fn is_axis_connection(from: &Desc, to: &Desc, off: Pos) -> bool {
    Dir::from_offset(off).is_some_and(|d| from.has_shaft(d) && to.has_shaft(d.opposite()))
}

/// Which of two connected blocks breaks (`propagateNewSource`'s `world.destroyBlock(pos)`): the
/// block the rotation comes from, unless only the block it reaches was just placed (Create then
/// propagates from that new block).
fn pick_break(cur: Pos, next: Pos, prefer: &BTreeSet<Pos>) -> Pos {
    if prefer.contains(&next) && !prefer.contains(&cur) {
        next
    } else {
        cur
    }
}

/// Every position connected to `seeds`, given a way to describe a position's block.
pub fn gather(
    seeds: impl IntoIterator<Item = Pos>,
    mut describe: impl FnMut(Pos) -> Option<Node>,
    limit: usize,
) -> BTreeMap<Pos, Node> {
    let mut found: BTreeMap<Pos, Node> = BTreeMap::new();
    let mut missing: BTreeSet<Pos> = BTreeSet::new();
    let mut queue = VecDeque::new();
    for s in seeds {
        if found.contains_key(&s) || missing.contains(&s) {
            continue;
        }
        match describe(s) {
            Some(n) => {
                found.insert(s, n);
                queue.push_back(s);
            }
            None => {
                missing.insert(s);
            }
        }
    }
    while let Some(cur) = queue.pop_front() {
        if found.len() >= limit {
            break;
        }
        let here_node = found[&cur];
        let here = here_node.desc;
        let offsets: Vec<Pos> = reach(&here_node).collect();
        for off in offsets {
            let next = add(cur, off);
            if found.contains_key(&next) || missing.contains(&next) {
                continue;
            }
            match describe(next) {
                Some(n) if chain_link(&here_node, &n, off).is_some() || connected(&here, &n.desc, sub(next, cur)) => {
                    found.insert(next, n);
                    queue.push_back(next);
                }
                Some(_) => {}
                None => {
                    missing.insert(next);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::kinds::describe;
    use super::*;

    fn node(block: &str, props: &[(&str, &str)], generated: f32) -> Node {
        let owned: Vec<(String, String)> = props
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let prop = move |k: &str| owned.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        Node {
            desc: describe(block, &prop).unwrap(),
            generated,
            driven: false,
            target: 0.0,
            sequence: None,
            links: [None; 4],
        }
    }

    fn line(blocks: Vec<(Pos, Node)>) -> BTreeMap<Pos, Node> {
        blocks.into_iter().collect()
    }

    #[test]
    fn a_crank_turns_a_line_of_shafts_at_its_speed() {
        let crank = node("hand_crank", &[("facing", "east")], 32.0);
        let nodes = line(vec![
            ([0, 0, 0], crank),
            ([-1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            ([-2, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            // Across the line's axis: not connected.
            ([-2, 1, 0], node("shaft", &[("axis", "x")], 0.0)),
        ]);
        let sol = solve(&nodes, &BTreeSet::new());
        assert_eq!(sol.outcomes[&[-2, 0, 0]].speed, 32.0);
        assert_eq!(sol.outcomes[&[-2, 1, 0]].network, None);
        assert!(sol.breaks.is_empty());
        // 8 su/rpm at 32 rpm, nothing loaded.
        assert_eq!(
            sol.networks[0],
            Totals {
                stress: 0.0,
                capacity: 256.0
            }
        );
    }

    #[test]
    fn meshing_cogwheels_turn_the_other_way_and_a_large_one_halves_the_speed() {
        let nodes = line(vec![
            ([0, 0, 0], node("creative_motor", &[("facing", "up")], 16.0)),
            ([0, 1, 0], node("cogwheel", &[("axis", "y")], 0.0)),
            ([1, 1, 0], node("cogwheel", &[("axis", "y")], 0.0)),
            ([2, 1, 1], node("large_cogwheel", &[("axis", "y")], 0.0)),
        ]);
        let sol = solve(&nodes, &BTreeSet::new());
        assert_eq!(sol.outcomes[&[0, 1, 0]].speed, 16.0);
        assert_eq!(sol.outcomes[&[1, 1, 0]].speed, -16.0);
        assert_eq!(sol.outcomes[&[2, 1, 1]].speed, 8.0);
    }

    #[test]
    fn a_gearbox_reverses_straight_through_and_turns_the_corner() {
        let nodes = line(vec![
            (
                [0, 0, -1],
                node("creative_motor", &[("facing", "south")], 16.0),
            ),
            ([0, 0, 0], node("gearbox", &[("axis", "y")], 0.0)),
            ([0, 0, 1], node("shaft", &[("axis", "z")], 0.0)),
            ([1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            ([-1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
        ]);
        let sol = solve(&nodes, &BTreeSet::new());
        // Entered from the north: the south face turns the other way, the east face the same way
        // (positive against negative), the west face the other way.
        assert_eq!(sol.outcomes[&[0, 0, 1]].speed, -16.0);
        assert_eq!(sol.outcomes[&[1, 0, 0]].speed, 16.0);
        assert_eq!(sol.outcomes[&[-1, 0, 0]].speed, -16.0);
    }

    #[test]
    fn a_heavy_load_overstresses_the_network_and_stops_it() {
        let nodes = line(vec![
            ([0, 0, 0], node("hand_crank", &[("facing", "up")], 32.0)),
            ([0, -1, 0], node("shaft", &[("axis", "y")], 0.0)),
            (
                [0, -2, 0],
                node("mechanical_press", &[("facing", "north")], 0.0),
            ),
        ]);
        // The press's shaft runs north-south; the shaft above it is vertical: not connected.
        let sol = solve(&nodes, &BTreeSet::new());
        assert_eq!(sol.outcomes[&[0, -2, 0]].network, None);

        let nodes = line(vec![
            ([0, 0, 0], node("hand_crank", &[("facing", "east")], 32.0)),
            (
                [-1, 0, 0],
                node("mechanical_press", &[("facing", "east")], 0.0),
            ),
            (
                [-2, 0, 0],
                node("mechanical_press", &[("facing", "east")], 0.0),
            ),
        ]);
        let sol = solve(&nodes, &BTreeSet::new());
        // Two presses take 2 * 8 * 32 = 512 su; a crank gives 8 * 32 = 256.
        assert_eq!(
            sol.networks[0],
            Totals {
                stress: 512.0,
                capacity: 256.0
            }
        );
        assert_eq!(sol.effective_speed([-1, 0, 0]), 0.0);
    }

    #[test]
    fn a_motor_placed_against_a_running_line_follows_it_and_adds_its_capacity() {
        let nodes = line(vec![
            (
                [0, 0, 0],
                node("creative_motor", &[("facing", "east")], 16.0),
            ),
            ([1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            (
                [2, 0, 0],
                node("creative_motor", &[("facing", "west")], -16.0),
            ),
        ]);
        let sol = solve(&nodes, &BTreeSet::from([[2, 0, 0]]));
        assert!(sol.breaks.is_empty());
        assert_eq!(sol.driven, BTreeSet::from([[2, 0, 0]]));
        assert_eq!(sol.effective_speed([1, 0, 0]), 16.0);
        assert_eq!(sol.effective_speed([2, 0, 0]), 16.0);
        assert_eq!(sol.networks[0].capacity, 2.0 * 16384.0 * 16.0);
        // Next tick, remembered as driven, it still follows.
        let mut later = nodes.clone();
        later.get_mut(&[2, 0, 0]).unwrap().driven = true;
        let sol = solve(&later, &BTreeSet::new());
        assert!(sol.breaks.is_empty());
        assert_eq!(sol.effective_speed([1, 0, 0]), 16.0);
        // Alone, it drives again.
        later.remove(&[0, 0, 0]);
        let sol = solve(&later, &BTreeSet::new());
        assert!(sol.driven.is_empty());
        assert_eq!(sol.effective_speed([1, 0, 0]), -16.0);
    }

    #[test]
    fn a_faster_motor_placed_the_same_way_takes_the_line_over() {
        // Oracle (scenarios/q2.json motor_later_same_way_faster): A east at 16, B west set to -32
        // placed against the line later: everything turns at 32 and nothing breaks.
        let nodes = line(vec![
            (
                [0, 0, 0],
                node("creative_motor", &[("facing", "east")], 16.0),
            ),
            ([1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            (
                [2, 0, 0],
                node("creative_motor", &[("facing", "west")], 32.0),
            ),
        ]);
        let sol = solve(&nodes, &BTreeSet::from([[2, 0, 0]]));
        assert!(sol.breaks.is_empty());
        assert_eq!(sol.driven, BTreeSet::from([[0, 0, 0]]));
        assert_eq!(sol.effective_speed([0, 0, 0]), 32.0);
        assert_eq!(sol.effective_speed([1, 0, 0]), 32.0);
        assert_eq!(sol.effective_speed([2, 0, 0]), 32.0);
    }

    #[test]
    fn a_crank_turned_against_its_network_breaks() {
        let nodes = line(vec![
            (
                [0, 0, 0],
                node("creative_motor", &[("facing", "east")], 16.0),
            ),
            ([1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            ([2, 0, 0], node("hand_crank", &[("facing", "east")], 32.0)),
        ]);
        let sol = solve(&nodes, &BTreeSet::from([[2, 0, 0]]));
        assert!(
            sol.breaks.is_empty(),
            "the faster crank overpowers: {sol:?}"
        );
        let nodes = line(vec![
            (
                [0, 0, 0],
                node("creative_motor", &[("facing", "east")], 64.0),
            ),
            ([1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            (
                [2, 0, 0],
                // Turned backwards (sneaking).
                node("hand_crank", &[("facing", "east")], -32.0),
            ),
        ]);
        let sol = solve(&nodes, &BTreeSet::from([[2, 0, 0]]));
        assert_eq!(sol.breaks, BTreeSet::from([[2, 0, 0]]));
    }

    #[test]
    fn overspeed_breaks_the_block_the_rotation_comes_from() {
        // A 256 rpm motor into a large cog meshing a small one (512 rpm), all placed at once:
        // Create destroys the large cog it propagates from.
        let nodes = line(vec![
            (
                [0, 0, 0],
                node("creative_motor", &[("facing", "east")], 256.0),
            ),
            ([1, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            ([2, 0, 0], node("large_cogwheel", &[("axis", "x")], 0.0)),
            ([2, 1, 1], node("cogwheel", &[("axis", "x")], 0.0)),
        ]);
        let all = nodes.keys().copied().collect();
        assert_eq!(solve(&nodes, &all).breaks, BTreeSet::from([[2, 0, 0]]));
        // A small cog placed beside a running large one breaks itself.
        let sol = solve(&nodes, &BTreeSet::from([[2, 1, 1]]));
        assert_eq!(sol.breaks, BTreeSet::from([[2, 1, 1]]));
    }

    #[test]
    fn a_gear_loop_that_does_not_close_breaks() {
        let small = || node("cogwheel", &[("axis", "y")], 0.0);
        let nodes = line(vec![
            (
                [0, -1, 0],
                node("creative_motor", &[("facing", "up")], 16.0),
            ),
            ([0, 0, 0], small()),
            // A large cogwheel diagonal to it: half the speed, the other way.
            ([1, 0, 1], node("large_cogwheel", &[("axis", "y")], 0.0)),
            // Small cogs on both shafts, one level up.
            ([0, 1, 0], small()),
            ([1, 1, 1], small()),
            // One cog meshing with both: 16 rpm one way, 8 the other.
            ([1, 1, 0], small()),
        ]);
        let sol = solve(&nodes, &BTreeSet::from([[1, 1, 0]]));
        assert_eq!(sol.breaks, BTreeSet::from([[1, 1, 0]]));
    }

    #[test]
    fn a_speed_controller_turns_the_large_cogwheel_above_at_its_set_speed() {
        let mut controller = node("rotation_speed_controller", &[("axis", "x")], 0.0);
        controller.target = 64.0;
        let nodes = line(vec![
            (
                [0, 0, 0],
                node("creative_motor", &[("facing", "east")], 16.0),
            ),
            ([1, 0, 0], controller),
            ([2, 0, 0], node("shaft", &[("axis", "x")], 0.0)),
            ([1, 1, 0], node("large_cogwheel", &[("axis", "z")], 0.0)),
            ([1, 1, 1], node("shaft", &[("axis", "z")], 0.0)),
            (
                [1, 1, 2],
                node("mechanical_press", &[("facing", "south")], 0.0),
            ),
        ]);
        let all: BTreeSet<Pos> = nodes.keys().copied().collect();
        let found = gather([[0, 0, 0]], |p| nodes.get(&p).copied(), 100);
        assert_eq!(
            found.len(),
            nodes.len(),
            "the cogwheel joins through the controller"
        );
        let sol = solve(&nodes, &all);
        assert!(sol.breaks.is_empty(), "{sol:?}");
        assert_eq!(sol.outcomes[&[2, 0, 0]].speed, 16.0);
        assert_eq!(sol.outcomes[&[1, 1, 0]].speed, 64.0);
        assert_eq!(sol.outcomes[&[1, 1, 2]].speed, 64.0);
        // One network: the press loads the input at the output's speed (8 su/rpm * 64).
        assert_eq!(sol.networks[0].stress, 512.0);
        // Set to 0, or without an input, nothing turns above it.
        let mut off = nodes.clone();
        off.get_mut(&[1, 0, 0]).unwrap().target = 0.0;
        assert_eq!(solve(&off, &all).outcomes[&[1, 1, 0]].network, None);
        let mut alone = nodes.clone();
        alone.remove(&[0, 0, 0]);
        assert_eq!(solve(&alone, &all).outcomes[&[1, 1, 0]].network, None);
    }

    #[test]
    fn gather_follows_connections_only() {
        let mut world: BTreeMap<Pos, Node> = BTreeMap::new();
        world.insert([0, 0, 0], node("shaft", &[("axis", "x")], 0.0));
        world.insert([1, 0, 0], node("shaft", &[("axis", "x")], 0.0));
        world.insert([0, 1, 0], node("shaft", &[("axis", "x")], 0.0));
        let found = gather([[0, 0, 0]], |p| world.get(&p).copied(), 1000);
        assert_eq!(
            found.keys().copied().collect::<Vec<_>>(),
            vec![[0, 0, 0], [1, 0, 0]]
        );
    }
}
