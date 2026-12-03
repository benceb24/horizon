//! What players see of super glue (`SuperGlueSelectionHandler.tick`): while a player holds
//! super glue, every glued area near them is outlined (`PASSIVE`, the one under the crosshair
//! `HIGHLIGHT`), and after a first click the box up to the block under the crosshair
//! (`currentSelectionBox`). The server sends each level's areas to its players
//! (`create:glue_boxes`) when they change and every two seconds.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Hand, LevelRef, LivingRef, PayloadCodec, PayloadId, Registrar, ServerHost,
    ToClient, WorldDepth, WorldDrawContext, WorldLine,
};

use super::glue::Glue;

#[derive(Debug, Clone, PayloadCodec)]
pub struct Boxes {
    pub dimension: String,
    /// `lo hi` per area, `;` between areas.
    pub boxes: String,
}

static SEND: OnceLock<ToClient<Boxes>> = OnceLock::new();
static DIRTY: AtomicBool = AtomicBool::new(true);
/// The client's copy: its level and areas; the first corner clicked.
static SEEN: Mutex<(String, Vec<Glue>)> = Mutex::new((String::new(), Vec::new()));
static FIRST: Mutex<Option<[i32; 3]>> = Mutex::new(None);

/// `SuperGlueSelectionHandler.PASSIVE`, `HIGHLIGHT`, `FAIL`.
const PASSIVE: u32 = 0xFF4D_9162;
const HIGHLIGHT: u32 = 0xFF68_C586;
const SELECTING: u32 = 0xFF68_C586;
/// How far from the player areas are outlined.
const RANGE: f64 = 24.0;

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_client_typed::<Boxes>(
        PayloadId("create:glue_boxes".into()),
        |packet, _cx| {
            *SEEN.lock().unwrap() = (packet.dimension.clone(), parse(&packet.boxes));
            Ok(())
        },
    );
    let _ = SEND.set(token);
}

pub fn changed() {
    DIRTY.store(true, Ordering::Relaxed);
}

fn parse(s: &str) -> Vec<Glue> {
    s.split(';')
        .filter_map(|b| {
            let n: Vec<i32> = b.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            (n.len() == 6).then(|| Glue::new([n[0], n[1], n[2]], [n[3], n[4], n[5]]))
        })
        .collect()
}

/// Sends the level's areas to its players when they changed, else every 40 ticks.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, glues: &super::glue::Glues) {
    let time = level.game_time(&*host).unwrap_or(0);
    if !DIRTY.load(Ordering::Relaxed) && time % 40 != 0 {
        return;
    }
    let Some(token) = SEND.get() else { return };
    let players = level.online_players(&*host).unwrap_or_default();
    let packet = Boxes {
        dimension: level.dimension_id().to_owned(),
        boxes: glues.encoded(&*host, level.dimension_id()),
    };
    for p in players {
        let _ = token.send(host, p, &packet);
    }
    if level.dimension_id() == "minecraft:overworld" {
        DIRTY.store(false, Ordering::Relaxed);
    }
}

fn holds_glue(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else {
        return false;
    };
    let living = LivingRef::new(player.entity());
    [Hand::Main, Hand::Off].into_iter().any(|h| {
        living
            .hand_item(host, h)
            .is_some_and(|s| s.item().id(host) == "create:super_glue")
    })
}

/// The client saw a glue click on `pos`: the first corner, or the box done.
pub fn clicked(pos: [i32; 3]) {
    let mut first = FIRST.lock().unwrap();
    *first = match *first {
        Some(a) if a != pos => None,
        _ => Some(pos),
    };
}

fn outline(lines: &mut Vec<WorldLine>, lo: [f64; 3], hi: [f64; 3], color: u32, width: f32) {
    let c = |i: usize| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    };
    for a in 0..8usize {
        for bit in [1usize, 2, 4] {
            if a & bit == 0 {
                lines.push(WorldLine::new(c(a), c(a | bit), color, width, WorldDepth::Tested));
            }
        }
    }
}

/// Outlines the areas near the player while they hold super glue.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    if !holds_glue(host) {
        *FIRST.lock().unwrap() = None;
        return;
    }
    let Some(camera) = host.camera() else { return };
    let eye = camera.position;
    let target = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    };
    let mut lines = Vec::new();
    let (dim, areas) = SEEN.lock().unwrap().clone();
    if dim == host.dimension() {
        for g in &areas {
            let lo = g.lo.map(|v| v as f64);
            let hi = g.hi.map(|v| v as f64 + 1.0);
            let near = (0..3).all(|i| eye[i] > lo[i] - RANGE && eye[i] < hi[i] + RANGE);
            if !near {
                continue;
            }
            let hovered = target.is_some_and(|t| g.contains(t));
            let (color, width) = if hovered { (HIGHLIGHT, 3.0) } else { (PASSIVE, 1.5) };
            let pad = 1.0 / 128.0;
            outline(
                &mut lines,
                lo.map(|v| v - pad),
                hi.map(|v| v + pad),
                color,
                width,
            );
        }
    }
    if let (Some(a), Some(b)) = (*FIRST.lock().unwrap(), target) {
        let g = Glue::new(a, b);
        outline(
            &mut lines,
            g.lo.map(|v| v as f64 - 1.0 / 64.0),
            g.hi.map(|v| v as f64 + 1.0 + 1.0 / 64.0),
            SELECTING,
            3.0,
        );
    }
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
}
