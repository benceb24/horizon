//! `TrackGraphHelper`: the place on the graph a block at a track block points at.

use std::sync::Arc;

use super::location::{Discovered, NodeLoc};
use super::railways::Railways;
use super::tracks::{self, TrackWorld};
use crate::trains::track::mth::{self, V3};

/// `TrackGraphLocation`: a graph, an edge (from, to) and a distance along it from `from`.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphLocation {
    pub graph: u128,
    pub edge: [NodeLoc; 2],
    pub position: f64,
}

const EPS: f64 = 2.4414062E-4_f32 as f64;

fn mul(v: V3, m: V3) -> V3 {
    [v[0] * m[0], v[1] * m[1], v[2] * m[2]]
}

fn graph_with_node(rw: &Railways, loc: &NodeLoc) -> Option<u128> {
    rw.graph_at(loc).map(|g| g.id)
}

/// `getGraphLocationAt`: `front` is the target direction (`AxisDirection.POSITIVE`), `axis` the
/// target axis.
pub fn location_at(rw: &Railways, world: &dyn TrackWorld, dim: &Arc<str>, pos: [i32; 3], front: bool, axis: V3) -> Option<GraphLocation> {
    let track = world.track(dim, pos)?;
    let axis = mth::scale(axis, if front { 1.0 } else { -1.0 });
    let length = mth::length_sqr(axis).sqrt();
    let start = track.center(pos);
    let location = NodeLoc::new(start, dim);
    let mut graph = graph_with_node(rw, &location);
    if let Some(g) = graph.and_then(|id| rw.graph(id))
        && g.has(&location)
    {
        for (back, edge) in g.connections(&location) {
            let direction = edge.direction(true);
            if mth::distance_sqr(mth::scale(direction, length), mth::scale(axis, -1.0)) <= EPS {
                return Some(GraphLocation { graph: g.id, edge: [location.clone(), back.clone()], position: 0.0 });
            }
        }
    }

    let ends = tracks::connected(world, dim, pos, &track, true, None);
    let mut front_node: Option<NodeLoc> = None;
    let mut back_node: Option<NodeLoc> = None;
    let mut position = 0.0;
    let mut single = true;
    for end in ends {
        let mut current: Discovered = end;
        let offset = mth::scale(mth::normalize(mth::sub(current.loc.location(), start)), length);
        let compare = mth::normalize(mul(offset, [1.0, 0.0, 1.0]));
        let forward = mth::distance_sqr(compare, mth::normalize(mul(axis, [-1.0, 0.0, -1.0]))) < EPS;
        let backwards = mth::distance_sqr(compare, mth::normalize(mul(axis, [1.0, 0.0, 1.0]))) < EPS;
        if !(forward || backwards) {
            continue;
        }
        let mut previous: Option<NodeLoc> = None;
        let mut distance = 0.0;
        let mut i = 0;
        while i < 100 && distance < 32.0 {
            i += 1;
            if graph.is_none() {
                graph = graph_with_node(rw, &current.loc);
            }
            if let Some(g) = graph.and_then(|id| rw.graph(id))
                && g.has(&current.loc)
            {
                if forward {
                    front_node = Some(current.loc.clone());
                }
                if backwards {
                    back_node = Some(current.loc.clone());
                    position = distance + length / 2.0;
                }
                break;
            }
            single = false;
            let here = current.loc.location();
            let want = if forward { mth::scale(axis, -1.0) } else { axis };
            let mut next: Option<Discovered> = None;
            for d in tracks::walk(world, &current.loc, true) {
                if previous.as_ref() == Some(&d.loc) {
                    continue;
                }
                let diff = mth::sub(d.loc.location(), here);
                if mth::distance_sqr(want, mth::scale(mth::normalize(diff), length)) <= EPS {
                    distance += mth::length_sqr(diff).sqrt();
                    next = Some(d);
                    break;
                }
            }
            match next {
                Some(d) => {
                    previous = Some(current.loc.clone());
                    current = d;
                }
                // Create walks on in place until its limits; nothing changes then.
                None => break,
            }
        }
    }
    let (front_node, back_node) = (front_node?, back_node?);
    if single {
        position = mth::distance(front_node.location(), back_node.location()) / 2.0;
    }
    Some(GraphLocation { graph: graph?, edge: [back_node, front_node], position })
}

/// `getBezierGraphLocationAt`: the curve of track block `pos` keyed `key` (its other end),
/// at segment `segment`.
pub fn bezier_location_at(
    rw: &Railways,
    world: &dyn TrackWorld,
    dim: &Arc<str>,
    pos: [i32; 3],
    front: bool,
    key: [i32; 3],
    segment: i32,
) -> Option<GraphLocation> {
    let track = world.track(dim, pos)?;
    let bc = track.curves.iter().find(|c| c.key() == key)?;
    if !bc.primary {
        return None;
    }
    let mut target = NodeLoc::new(bc.starts[1], dim);
    if let Some(s) = bc.smoothing {
        target.yo = s[1];
    }
    for location in tracks::connected(world, dim, pos, &track, true, None) {
        let Some(g) = rw.graph_at(&location.loc) else { continue };
        if !g.has(&target) {
            continue;
        }
        let Some(edge) = g.edge(&location.loc, &target) else { continue };
        let mut out = GraphLocation {
            graph: g.id,
            edge: [location.loc.clone(), target.clone()],
            position: f64::from((segment + 1) as f32 / 2.0),
        };
        if front {
            out.edge.swap(0, 1);
            out.position = edge.length() - out.position;
        }
        return Some(out);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trains::graph::location::{OVERWORLD, dim};
    use crate::trains::graph::propagate::on_rail_added;
    use crate::trains::graph::tracks::tests::MapWorld;

    #[test]
    fn a_block_in_a_row_sits_halfway_along_its_edge() {
        let mut w = MapWorld::default();
        // x = 0..=9: nodes at the ends x = 0 and x = 10.
        w.row_x([0, 64, 0], 10);
        let d = dim(OVERWORLD);
        let mut rw = Railways::default();
        on_rail_added(&mut rw, &w, &d, [0, 64, 0]);
        // Facing +x (Create's "front" walk goes against the axis): the edge starts at the node
        // ahead (x = 10), whose distance to the block's centre (x = 3.5) is 6.5.
        let at = location_at(&rw, &w, &d, [3, 64, 0], true, [1.0, 0.0, 0.0]).unwrap();
        assert_eq!(at.edge[0].location()[0], 10.0);
        assert_eq!(at.edge[1].location()[0], 0.0);
        assert_eq!(at.position, 6.5);
        // Facing -x: from x = 0, 3.5 blocks.
        let at = location_at(&rw, &w, &d, [3, 64, 0], false, [1.0, 0.0, 0.0]).unwrap();
        assert_eq!(at.edge[0].location()[0], 0.0);
        assert_eq!(at.position, 3.5);
    }
}
