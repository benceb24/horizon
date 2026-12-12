//! Which trains are on which edge. Package T4 (trains moving) writes it every tick from its
//! carriages' positions; T6 (signals) and T7 (navigation) read it. It is rebuilt each tick, so
//! it is not saved: a train re-enters it on its first tick after a load.
//!
//! The graph code tells it when a node goes (a train on one of its edges leaves the track:
//! Create's `Train.detachFromTracks`, read by T4 with [`detached`]) and when graphs merge or
//! split (a train follows its edges to the new graph id: `Train.graph`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use super::location::NodeLoc;
use super::model::Graph;

#[derive(Default)]
struct State {
    /// The edges each train is on: graph id, then the edge's two nodes (either direction).
    on: BTreeMap<u128, (u128, Vec<[NodeLoc; 2]>)>,
    /// Trains whose track went away since T4 last asked.
    detached: BTreeSet<u128>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut s = STATE.lock().unwrap();
    f(s.get_or_insert_with(State::default))
}

/// Train `train` is now on these edges of `graph` (replaces what it was on).
pub fn set(train: u128, graph: u128, edges: Vec<[NodeLoc; 2]>) {
    with(|s| {
        s.on.insert(train, (graph, edges));
    });
}

/// Train `train` is on no track (disassembled, derailed).
pub fn clear(train: u128) {
    with(|s| {
        s.on.remove(&train);
    });
}

/// The trains on the edge `a`–`b` of `graph`, either direction.
pub fn trains_on(graph: u128, a: &NodeLoc, b: &NodeLoc) -> Vec<u128> {
    with(|s| {
        s.on.iter()
            .filter(|(_, (g, edges))| *g == graph && edges.iter().any(|[x, y]| (x == a && y == b) || (x == b && y == a)))
            .map(|(t, _)| *t)
            .collect()
    })
}

/// The graph and edges train `train` is on.
pub fn of(train: u128) -> Option<(u128, Vec<[NodeLoc; 2]>)> {
    with(|s| s.on.get(&train).cloned())
}

/// Trains that lost their track since the last call (`detachFromTracks`), taken.
pub fn detached() -> Vec<u128> {
    with(|s| std::mem::take(&mut s.detached).into_iter().collect())
}

/// `TrackGraph.removeNode`: trains on an edge of the node leave the track.
pub(super) fn node_removed(graph: u128, loc: &NodeLoc) {
    with(|s| {
        let gone: Vec<u128> = s
            .on
            .iter()
            .filter(|(_, (g, edges))| *g == graph && edges.iter().any(|[a, b]| a == loc || b == loc))
            .map(|(t, _)| *t)
            .collect();
        for t in gone {
            s.on.remove(&t);
            s.detached.insert(t);
        }
    });
}

/// `transferAll`: trains on `from` are now on `to`.
pub(super) fn graph_merged(from: u128, to: u128) {
    with(|s| {
        for (g, _) in s.on.values_mut() {
            if *g == from {
                *g = to;
            }
        }
    });
}

/// `transfer`: trains on edges that moved to the split-off graph follow them.
pub(super) fn graph_split(from: u128, to: &Graph) {
    with(|s| {
        for (g, edges) in s.on.values_mut() {
            if *g == from && edges.iter().any(|[a, _]| to.has(a)) {
                *g = to.id;
            }
        }
    });
}
