//! `TrackGraphVisualizer.visualiseSignalEdgeGroups`: while the player holds a signal item, each
//! track edge within 50 blocks shows the colour of its signal block, as a thick line just above
//! the rails.
//!
//! The graph stays on the server, so the client asks for the lines around it twice a second
//! (`create:signal_groups_query`) and the server answers with them
//! (`create:signal_groups_answer`).

use std::sync::{Mutex, OnceLock};

use mod_api::{ClientHost, Hand, LevelRef, LivingRef, PayloadCodec, PayloadId, Registrar, ServerHost, ToClient, ToServer};

use super::boundary;
use super::groups;
use crate::trains::graph::location::NodeLoc;
use crate::trains::graph::model::{Graph, PointType};
use crate::trains::graph::railways::Railways;
use crate::trains::track::mth::{self, V3};

#[derive(Debug, Clone, PayloadCodec)]
pub struct GroupsQuery {
    /// `dimension x y z`: the camera.
    pub spot: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct GroupsAnswer {
    /// `x1 y1 z1 x2 y2 z2 rgb` per line, lines split by `;`.
    pub lines: String,
}

static ASK: OnceLock<ToServer<GroupsQuery>> = OnceLock::new();
static TELL: OnceLock<ToClient<GroupsAnswer>> = OnceLock::new();

/// The lines this client shows, and the ticks since it last asked.
static CLIENT: Mutex<(Vec<(V3, V3, u32)>, u32)> = Mutex::new((Vec::new(), 0));

const RANGE: f64 = 50.0;
const MAX_LINES: usize = 4096;
/// `lineWidth(0.125)`.
const WIDTH: f64 = 0.125;

type Line = (V3, V3, u32);

fn add(v: V3, y: f64) -> V3 {
    [v[0], v[1] + y, v[2]]
}

fn group_color(rw: &Railways, id: Option<u128>) -> Option<u32> {
    let id = id.filter(|g| groups::exists(rw, *g))?;
    Some(groups::COLORS[groups::color(rw, id)].1)
}

/// The lines of one graph around `camera`.
fn graph_lines(rw: &Railways, g: &Graph, dim: &str, camera: V3, out: &mut Vec<Line>) {
    for (node, map) in &g.edges {
        if &*node.dim != dim || mth::distance(node.location(), camera) > RANGE {
            continue;
        }
        for (other, edge) in map {
            if out.len() >= MAX_LINES {
                return;
            }
            if edge.inter_dimensional {
                continue;
            }
            // Each edge once: from its lesser node, unless the other end is out of range.
            if other > node && mth::distance(other.location(), camera) <= RANGE {
                continue;
            }
            let y = if other > node { 6.0 } else { 5.0 } / 64.0;
            let length = edge.length();
            let signals: Vec<_> = edge
                .data
                .points
                .iter()
                .filter_map(|id| g.points.get(id))
                .filter(|p| p.kind == PointType::Signal)
                .collect();
            let facing = |p: &crate::trains::graph::model::EdgePoint, n: &NodeLoc| boundary::group(p, p.is_primary(n));
            if let Some(turn) = &edge.turn {
                let segments = turn.runtime().segments.max(1);
                if edge.data.has_signal_boundaries() {
                    let mut it = signals.iter();
                    let Some(mut current) = it.next().copied() else { continue };
                    let mut at = current.location_on(node, length);
                    let Some(mut colour) = group_color(rw, facing(current, node)) else { continue };
                    let mut boundary_left = true;
                    let mut previous: Option<V3> = None;
                    for i in 0..=segments {
                        let f = f64::from(i as f32 / segments as f32);
                        let position = f * length;
                        let mut here = edge.position(f);
                        if let Some(prev) = previous {
                            if boundary_left && position > at {
                                let stop = edge.position((at - WIDTH) / length);
                                out.push((add(prev, y), add(stop, y), colour));
                                here = edge.position((at + WIDTH) / length);
                                previous = Some(here);
                                if let Some(c) = group_color(rw, facing(current, other)) {
                                    colour = c;
                                }
                                match it.next() {
                                    Some(n) => {
                                        current = n;
                                        at = n.location_on(node, length);
                                    }
                                    None => boundary_left = false,
                                }
                            }
                            out.push((add(previous.unwrap_or(prev), y), add(here, y), colour));
                        }
                        previous = Some(here);
                    }
                }
                if let Some(c) = group_color(rw, edge.data.effective_group(g.id)) {
                    let mut previous: Option<V3> = None;
                    for i in 0..=segments {
                        let here = edge.position(f64::from(i as f32 / segments as f32));
                        if let Some(prev) = previous {
                            out.push((add(prev, y), add(here, y), c));
                        }
                        previous = Some(here);
                    }
                }
                continue;
            }
            let start = edge.position(0.0);
            let end = edge.position(1.0);
            if edge.data.has_signal_boundaries() && length > 0.0 {
                let mut prev = 0.0;
                let mut last = None;
                for p in &signals {
                    last = Some(*p);
                    if let Some(c) = group_color(rw, facing(p, node)) {
                        let from = edge.position(prev + if prev == 0.0 { 0.0 } else { 0.0625 / length });
                        prev = p.location_on(node, length) / length;
                        let to = edge.position(prev - 0.0625 / length);
                        out.push((add(from, y), add(to, y), c));
                    } else {
                        prev = p.location_on(node, length) / length;
                    }
                }
                if let Some(p) = last {
                    if let Some(c) = group_color(rw, facing(p, other)) {
                        out.push((add(edge.position(prev + 0.0625 / length), y), add(end, y), c));
                    }
                    continue;
                }
            }
            if let Some(c) = group_color(rw, edge.data.effective_group(g.id)) {
                out.push((add(start, y), add(end, y), c));
            }
        }
    }
}

fn answer(host: &dyn ServerHost, spot: &str) -> String {
    let mut it = spot.split_whitespace();
    let Some(dim) = it.next() else { return String::new() };
    let n: Vec<f64> = it.filter_map(|w| w.parse().ok()).collect();
    let Ok(camera) = <[f64; 3]>::try_from(n) else { return String::new() };
    let lines = crate::trains::graph::with(host, |rw| {
        let mut out = Vec::new();
        for g in &rw.graphs {
            graph_lines(rw, g, dim, camera, &mut out);
        }
        out
    });
    lines
        .iter()
        .map(|(a, b, c)| format!("{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {c}", a[0], a[1], a[2], b[0], b[1], b[2]))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<GroupsQuery>(PayloadId("create:signal_groups_query".into()), |packet, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let lines = answer(&*host, &packet.spot);
        if let Some(tell) = TELL.get() {
            let _ = tell.send(host, player, &GroupsAnswer { lines });
        }
        Ok(())
    });
    let _ = ASK.set(token);
    let token = view.play_to_client_typed::<GroupsAnswer>(PayloadId("create:signal_groups_answer".into()), |packet, _cx| {
        let lines = packet
            .lines
            .split(';')
            .filter_map(|l| {
                let n: Vec<f64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
                (n.len() == 7).then(|| ([n[0], n[1], n[2]], [n[3], n[4], n[5]], n[6] as u32))
            })
            .collect();
        CLIENT.lock().unwrap().0 = lines;
        Ok(())
    });
    let _ = TELL.set(token);
}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef) {}

fn holds_signal(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else { return false };
    LivingRef::new(player.entity())
        .hand_item(host, Hand::Main)
        .is_some_and(|s| s.item().id(host) == super::blocks::SIGNAL)
}

/// `TrackTargetingClient.clientTick` → `tickSignalOverlay`.
pub fn client_tick(host: &mut dyn ClientHost) {
    if !holds_signal(&*host) {
        let mut c = CLIENT.lock().unwrap();
        c.0.clear();
        c.1 = 0;
        return;
    }
    let ask = {
        let mut c = CLIENT.lock().unwrap();
        let due = c.1 == 0;
        c.1 = (c.1 + 1) % 10;
        due
    };
    if !ask {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let Some(eye) = player.entity().position(&*host) else { return };
    let spot = format!("{} {} {} {}", host.dimension(), eye[0], eye[1], eye[2]);
    if let Some(a) = ASK.get() {
        let _ = a.send(host, &GroupsQuery { spot });
    }
}

/// Each line as Create's outliner draws it: a box `WIDTH` thick.
pub fn world_draw(host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
    use mod_api::{WorldDepth, WorldQuad};
    if !holds_signal(host) {
        return;
    }
    let lines = CLIENT.lock().unwrap().0.clone();
    if lines.is_empty() {
        return;
    }
    let mut quads = Vec::with_capacity(lines.len() * 4);
    let h = WIDTH / 2.0;
    for (a, b, rgb) in lines {
        let d = mth::sub(b, a);
        if mth::length(d) < 1e-4 {
            continue;
        }
        let dir = mth::normalize(d);
        let side = {
            let s = mth::cross(dir, [0.0, 1.0, 0.0]);
            if mth::length(s) < 1e-4 { [1.0, 0.0, 0.0] } else { mth::normalize(s) }
        };
        let up = mth::normalize(mth::cross(side, dir));
        let s = mth::scale(side, h);
        let u = mth::scale(up, h);
        let corner = |p: V3, i: f64, j: f64| mth::add(mth::add(p, mth::scale(s, i)), mth::scale(u, j));
        let color = 0xFF00_0000 | rgb;
        for (i0, j0, i1, j1) in [(-1.0, 1.0, 1.0, 1.0), (1.0, -1.0, -1.0, -1.0), (1.0, 1.0, 1.0, -1.0), (-1.0, -1.0, -1.0, 1.0)] {
            quads.push(WorldQuad::new(
                [corner(a, i0, j0), corner(a, i1, j1), corner(b, i1, j1), corner(b, i0, j0)],
                color,
                WorldDepth::Tested,
            ));
        }
    }
    let _ = event.draw.quads(&quads);
}
