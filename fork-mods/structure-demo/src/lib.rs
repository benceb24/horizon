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
//! - `/structdemo status` says where each structure of the level is.
//! - `/structdemo stop` puts back every demo structure of the level at once, also those a save
//!   brought back (found by `level_structures` and their kind).
use std::sync::Mutex;

use mod_api::{
    BlockUpdateFlags, CommandArgumentValue, Flow, Hooks, HostSide, LevelRef, LevelTickPostEvent,
    MovingStructureId, RegisterCommandsEvent, RunModCommandEvent, ServerHost, StructureAssembly,
    StructureMotion, StructurePose, Text,
};

/// What the demo's structures do until they are put back.
#[derive(Clone, Copy)]
enum Drive {
    /// Turn by the engine's motion (no call per tick).
    Spin,
    /// Slide by a pose the mod sets each tick, from `start`.
    Slide { start: [f64; 3] },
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
                    let result = host.disassemble_structure(id);
                    say(
                        host,
                        format!("structdemo: #{} stopped: {result:?}", id.raw()),
                    );
                }
            }
            return Flow::Cancel;
        }
        let (Some(CommandArgumentValue::BlockPos(pos)), Some(CommandArgumentValue::Integer(ticks))) = (
            event.command.argument("pos"),
            event.command.argument("ticks"),
        ) else {
            return Flow::Continue;
        };
        let (pos, ticks) = (*pos, (*ticks).max(1));
        let id = match self.build(host, level, pos) {
            Ok(id) => id,
            Err(e) => {
                say(host, format!("structdemo: refused: {e}"));
                return Flow::Cancel;
            }
        };
        let drive = if verb == "spin" {
            let motion = StructureMotion {
                spin_axis: [0.0, 1.0, 0.0],
                spin_degrees: 4.5,
                ..StructureMotion::default()
            };
            let _ = host.set_structure_motion(id, motion);
            Drive::Spin
        } else {
            let start = host
                .structure_info(id)
                .map_or([0.0; 3], |info| info.pose.position);
            Drive::Slide { start }
        };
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
        jobs.retain_mut(|job| {
            job.done += 1;
            if let Drive::Slide { start } = job.drive {
                let pose = StructurePose {
                    position: [start[0] + 0.1 * f64::from(job.done), start[1], start[2]],
                    ..StructurePose::default()
                };
                let _ = host.set_structure_pose(job.id, pose);
            }
            if job.done < job.ticks {
                return true;
            }
            let _ = host.set_structure_motion(job.id, StructureMotion::default());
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
