//! Moving Structure Demo: the smallest use of the engine's moving structure API, and its test
//! in a real game (see README.md).
//!
//! - `/structdemo spin <pos> <ticks>` builds a 3x3 oak floor one block above `pos` (a gold
//!   block, the "bearing"), with a furnace facing east and stairs facing north on it, takes it
//!   out of the world as one structure turning about the centre block, spins it 4.5 degrees a
//!   tick about the vertical axis, and after `ticks` ticks puts it back: 20 ticks is a quarter
//!   turn, so the furnace faces north and the stairs west.
//! - `/structdemo slide <pos> <ticks>` builds the same, slides it a tenth of a block east each
//!   tick by setting its pose every tick (as a piston drives Create's), and puts it back.
//! - `/structdemo fast <pos> <ticks>` builds the same with a seat (an interaction entity kept
//!   on the floor with `structure_attach_entity`), holds still for 60 ticks (time to get on,
//!   summon a mob, sit down), then slides it 2 blocks a tick east for `ticks` ticks (a train at
//!   40 m/s), holds still 20 ticks and puts it back.
//! - `/structdemo turn <pos>` the same, but at 1 block a tick along 20 blocks east, a quarter
//!   circle of radius 8 to the left (it turns to face north as it goes) and 20 blocks north.
//! - `/structdemo poses` logs each tick's pose of every moving demo structure into the game
//!   log (`Host::log`), for comparing with what a client draws; again to stop.
//! - `/structdemo status` says where each structure of the level is.
//! - `/structdemo stop` puts back every demo structure of the level at once, also those a save
//!   brought back (found by `level_structures` and their kind).
use std::sync::Mutex;

use mod_api::{
    BlockUpdateFlags, CommandArgumentValue, Compound, Flow, Hooks, HostSide, LevelRef,
    LevelTickPostEvent, ModLogLevel, MovingStructureId, RegisterCommandsEvent, RunModCommandEvent,
    ServerHost, StructureAssembly, StructureMotion, StructurePose, Text, quaternion_axis_angle,
};

/// Ticks a fast scene holds still before it moves: time to get on and sit down.
const HOLD: i32 = 60;
/// Ticks it holds still at the end, before it is put back.
const REST: i32 = 20;
/// The turn scene's path: straight east, a quarter circle left, straight north (blocks).
const TURN_IN: f64 = 20.0;
const TURN_RADIUS: f64 = 8.0;
const TURN_OUT: f64 = 20.0;
/// Where the seat is kept: on top of the floor's south-west block (local, anchor-relative).
const SEAT: [f64; 3] = [-0.5, 1.0, 1.5];

/// Where the turn scene's pivot is `s` blocks along its path from `start`, and its heading
/// (degrees counterclockwise from above, 0 facing east as built).
fn turn_path(start: [f64; 3], s: f64) -> ([f64; 3], f64) {
    let arc = TURN_RADIUS * std::f64::consts::FRAC_PI_2;
    if s <= TURN_IN {
        return ([start[0] + s, start[1], start[2]], 0.0);
    }
    // The arc's centre is north of where the straight ends.
    let centre = [start[0] + TURN_IN, start[2] - TURN_RADIUS];
    if s <= TURN_IN + arc {
        let phi = (s - TURN_IN) / TURN_RADIUS;
        let p = [
            centre[0] + TURN_RADIUS * phi.sin(),
            start[1],
            centre[1] + TURN_RADIUS * phi.cos(),
        ];
        return (p, phi.to_degrees());
    }
    let t = s - TURN_IN - arc;
    ([centre[0] + TURN_RADIUS, start[1], centre[1] - t], 90.0)
}

/// What the demo's structures do until they are put back.
#[derive(Clone, Copy)]
enum Drive {
    /// Turn by the engine's motion (no call per tick).
    Spin,
    /// Slide by a pose the mod sets each tick, from `start`.
    Slide { start: [f64; 3] },
    /// Hold, then 2 blocks a tick east, then rest.
    Fast { start: [f64; 3] },
    /// Hold, then 1 block a tick along `turn_path`, then rest.
    Turn { start: [f64; 3] },
}

impl Drive {
    /// The pose `done` ticks in, for the scenes the mod drives.
    fn pose(self, done: i32, ticks: i32) -> Option<StructurePose> {
        let moving = |done: i32| f64::from((done - HOLD).clamp(0, ticks));
        let (position, heading) = match self {
            Drive::Spin => return None,
            Drive::Slide { start } => (
                [start[0] + 0.1 * f64::from(done), start[1], start[2]],
                0.0,
            ),
            Drive::Fast { start } => (
                [start[0] + 2.0 * moving(done), start[1], start[2]],
                0.0,
            ),
            Drive::Turn { start } => turn_path(start, moving(done)),
        };
        Some(StructurePose {
            position,
            rotation: quaternion_axis_angle([0.0, 1.0, 0.0], heading),
        })
    }
    /// How many ticks the scene runs before the structure is put back.
    fn length(self, ticks: i32) -> i32 {
        match self {
            Drive::Fast { .. } | Drive::Turn { .. } => HOLD + ticks + REST,
            _ => ticks,
        }
    }
}

struct Job {
    id: MovingStructureId,
    level: LevelRef,
    drive: Drive,
    ticks: i32,
    done: i32,
}

#[derive(Default)]
pub struct Mod {
    jobs: Mutex<Vec<Job>>,
    /// Whether each tick's pose is logged (`/structdemo poses`).
    log_poses: std::sync::atomic::AtomicBool,
}

/// The floor's blocks, by offset from the anchor (the floor's centre), with their states.
const FLOOR: [([i32; 3], &str); 11] = [
    ([-1, 0, -1], "minecraft:oak_planks"),
    ([0, 0, -1], "minecraft:oak_planks"),
    ([1, 0, -1], "minecraft:oak_planks"),
    ([-1, 0, 0], "minecraft:oak_planks"),
    ([0, 0, 0], "minecraft:oak_planks"),
    ([1, 0, 0], "minecraft:oak_planks"),
    ([-1, 0, 1], "minecraft:oak_planks"),
    ([0, 0, 1], "minecraft:oak_planks"),
    ([1, 0, 1], "minecraft:oak_planks"),
    ([1, 1, 0], "minecraft:furnace[facing=east,lit=false]"),
    (
        [0, 1, -1],
        "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]",
    ),
];

fn say(host: &mut dyn ServerHost, line: String) {
    let _ = host.commands().feedback(Text::literal(line));
}

impl Mod {
    /// Builds the demo floor above `bearing` and assembles it. The anchor is the floor's centre.
    fn build(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        bearing: [i32; 3],
    ) -> Result<MovingStructureId, String> {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let gold = host
            .block_state_id("minecraft:gold_block")
            .ok_or("no gold block")?;
        level
            .set_block(host, bearing, gold, flags)
            .map_err(|e| format!("{e:?}"))?;
        let anchor = [bearing[0], bearing[1] + 1, bearing[2]];
        let mut blocks = Vec::new();
        for (offset, name) in FLOOR {
            let state = host.block_state_id(name).ok_or(format!("no {name}"))?;
            let pos = [
                anchor[0] + offset[0],
                anchor[1] + offset[1],
                anchor[2] + offset[2],
            ];
            level
                .set_block(host, pos, state, flags)
                .map_err(|e| format!("{e:?}"))?;
            blocks.push(pos);
        }
        // Turning about the centre block's centre: its vertical axis is the bearing's.
        let assembly =
            StructureAssembly::new(anchor, blocks, [0.5, 0.5, 0.5]).with_kind("structdemo:floor");
        host.assemble_structure(level, &assembly)
            .map_err(|e| format!("{e:?}"))
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.extend([
            mod_api::Command::new("structdemo spin <pos:block_pos> <ticks:integer>"),
            mod_api::Command::new("structdemo slide <pos:block_pos> <ticks:integer>"),
            mod_api::Command::new("structdemo fast <pos:block_pos> <ticks:integer>"),
            mod_api::Command::new("structdemo turn <pos:block_pos>"),
            mod_api::Command::new("structdemo poses"),
            mod_api::Command::new("structdemo status"),
            mod_api::Command::new("structdemo stop"),
        ]);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let literals = &event.command.literals;
        if literals.first().map(String::as_str) != Some("structdemo") {
            return Flow::Continue;
        }
        let Some(dimension) = mod_api::__private::dimension_id(event.command.dimension) else {
            return Flow::Cancel;
        };
        let Some(level) = host.level(dimension) else {
            return Flow::Cancel;
        };
        let verb = literals.get(1).cloned().unwrap_or_default();
        if verb == "poses" {
            let on = !self
                .log_poses
                .fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
            say(host, format!("structdemo: pose log {}", if on { "on" } else { "off" }));
            return Flow::Cancel;
        }
        if verb == "status" {
            let ids = host.level_structures(level);
            say(host, format!("structdemo: {} structure(s)", ids.len()));
            for id in ids {
                if let Some(info) = host.structure_info(id) {
                    let p = info.pose.position;
                    say(
                        host,
                        format!(
                            "structdemo: #{} {} blocks at {:.2} {:.2} {:.2} turned {:?}",
                            id.raw(),
                            info.blocks,
                            p[0],
                            p[1],
                            p[2],
                            info.pose.rotation.map(|v| (v * 1000.0).round() / 1000.0),
                        ),
                    );
                }
            }
            return Flow::Cancel;
        }
        if verb == "stop" {
            // Every demo structure of the level, also those a save brought back.
            self.jobs.lock().unwrap().retain(|j| j.level != level);
            for id in host.level_structures(level) {
                if host
                    .structure_info(id)
                    .is_some_and(|i| i.kind == "structdemo:floor")
                {
                    let _ = host.set_structure_motion(id, StructureMotion::default());
                    for seat in host.structure_attached(id) {
                        let _ = host.entity_discard(seat.entity);
                    }
                    let result = host.disassemble_structure(id);
                    say(
                        host,
                        format!("structdemo: #{} stopped: {result:?}", id.raw()),
                    );
                }
            }
            return Flow::Cancel;
        }
        let Some(CommandArgumentValue::BlockPos(pos)) = event.command.argument("pos") else {
            return Flow::Continue;
        };
        let ticks = match event.command.argument("ticks") {
            Some(CommandArgumentValue::Integer(ticks)) => *ticks,
            // The turn scene's whole path at 1 block a tick.
            _ => (TURN_IN + TURN_RADIUS * std::f64::consts::FRAC_PI_2 + TURN_OUT).ceil() as i32,
        };
        let (pos, ticks) = (*pos, ticks.max(1));
        let id = match self.build(host, level, pos) {
            Ok(id) => id,
            Err(e) => {
                say(host, format!("structdemo: refused: {e}"));
                return Flow::Cancel;
            }
        };
        let start = host
            .structure_info(id)
            .map_or([0.0; 3], |info| info.pose.position);
        let drive = match verb.as_str() {
            "spin" => {
                let motion = StructureMotion {
                    spin_axis: [0.0, 1.0, 0.0],
                    spin_degrees: 4.5,
                    ..StructureMotion::default()
                };
                let _ = host.set_structure_motion(id, motion);
                Drive::Spin
            }
            "fast" => Drive::Fast { start },
            "turn" => Drive::Turn { start },
            _ => Drive::Slide { start },
        };
        if matches!(drive, Drive::Fast { .. } | Drive::Turn { .. }) {
            // A seat: an interaction entity kept on the floor, which a player or mob rides
            // (`/ride <who> mount @e[type=interaction,limit=1,sort=nearest]`).
            let info = host.structure_info(id);
            let seat_at = info.as_ref().map(|i| i.to_world(SEAT));
            let seat = seat_at.and_then(|at| {
                let mut nbt = Compound::new();
                nbt.insert("width".into(), mod_api::Tag::Float(0.8f32.to_bits()));
                nbt.insert("height".into(), mod_api::Tag::Float(0.6f32.to_bits()));
                host.summon(dimension, "minecraft:interaction", at, nbt)
            });
            let attached = seat
                .and_then(|seat| host.entity(seat))
                .map(|seat| host.structure_attach_entity(id, seat, SEAT));
            say(host, format!("structdemo: seat {seat:?} attached {attached:?}"));
        }
        say(
            host,
            format!("structdemo: assembled #{} for {ticks} ticks", id.raw()),
        );
        self.jobs.lock().unwrap().push(Job {
            id,
            level,
            drive,
            ticks,
            done: 0,
        });
        Flow::Cancel
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        if !event.level.in_place(&*host) {
            return;
        }
        // Take this level's jobs out, so no lock is held across a host call.
        let mut jobs: Vec<Job> = {
            let mut all = self.jobs.lock().unwrap();
            let (mine, rest): (Vec<Job>, Vec<Job>) =
                all.drain(..).partition(|j| j.level == event.level);
            *all = rest;
            mine
        };
        let log_poses = self.log_poses.load(std::sync::atomic::Ordering::Relaxed);
        jobs.retain_mut(|job| {
            job.done += 1;
            if let Some(pose) = job.drive.pose(job.done, job.ticks) {
                let _ = host.set_structure_pose(job.id, pose);
            }
            if log_poses && let Some(info) = host.structure_info(job.id) {
                let p = info.pose.position;
                let attached = host.structure_attached(job.id);
                host.log(
                    ModLogLevel::Info,
                    &format!(
                        "structdemo pose #{} tick {} at {:.4} {:.4} {:.4} rot {:?} attached {}",
                        job.id.raw(),
                        job.done,
                        p[0],
                        p[1],
                        p[2],
                        info.pose.rotation.map(|v| (v * 10000.0).round() / 10000.0),
                        attached.len()
                    ),
                );
            }
            if job.done < job.drive.length(job.ticks) {
                return true;
            }
            let _ = host.set_structure_motion(job.id, StructureMotion::default());
            // The seat goes with the floor.
            for seat in host.structure_attached(job.id) {
                let _ = host.entity_discard(seat.entity);
            }
            match host.disassemble_structure(job.id) {
                Ok(report) => log_line(
                    host,
                    format!(
                        "structdemo: #{} put back at {:?}, turns {:?}, {} placed, {} dropped",
                        job.id.raw(),
                        report.anchor,
                        report.quarter_turns,
                        report.placed,
                        report.dropped
                    ),
                ),
                Err(e) => log_line(
                    host,
                    format!("structdemo: #{} not put back: {e:?}", job.id.raw()),
                ),
            }
            false
        });
        self.jobs.lock().unwrap().extend(jobs);
    }
}

/// A line every player reads in chat: the demo's result, where a test can read it.
fn log_line(host: &mut dyn ServerHost, line: String) {
    let _ = host.messages().broadcast(Text::literal(line));
}
