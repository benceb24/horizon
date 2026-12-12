//! The steam whistle (`decoration/steamWhistle`): a block on a fluid tank that sounds while
//! powered and the tank's boiler is heated.
//!
//! Server (`WhistleBlockEntity.updatePitch`, `WhistleBlock.neighborChanged`): `Pitch` counts the
//! extensions above, 2 a double block and 1 for a single one at the top, at most 24; `powered`
//! follows the neighbour signal. Create's client reads the boiler's heat from the tank; the port
//! works that out on the server (`HorizonLit`: powered, and a heater under the tank's controller
//! as `BoilerData` counts them: a lit blaze burner or a passive heater) and syncs it.
//!
//! Client (`tickAudio`, `WhistleSoundInstance`): while lit a looping sound by the size (small:
//! `whistle_high`, medium: `whistle`, large: `whistle_low`) fades in at .25 a tick from .05, at
//! pitch `2^(-Pitch/12)`, with a chiff when it starts; unlit it fades out at .25 a tick. A
//! whistle is known to the client once it was drawn (the port has no client block entity tick).
//!
//! Placement (`getStateForPlacement`): on a tank's side it hangs on the wall, facing away; on top
//! it stands facing the player. A steam whistle used on a whistle or its extension grows it
//! (`incrementSize`): a single extension above, then double, up to 6 blocks.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntitySubmitEvent, BlockEntityTickEvent, ClientHost, Compound, Host, HostSide, InteractionResult,
    LevelRef, ServerHost, SoundPlay, SoundRef, SoundSource, Tag, UsePhase,
};

use crate::fx::sounds;
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look};
use crate::kinetics::world::{bool_tag, get_bool, get_i32};

pub const PITCH: &str = "Pitch";
pub const LIT: &str = "HorizonLit";
const EXTENSION: &str = "create:steam_whistle_extension";
const WHISTLE: &str = "create:steam_whistle";

/// A block entity with no shafts: the whistle isn't part of any network.
pub fn describe(_prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    Some(Desc { look: Look::None, ..Desc::new(Axis::Y, 0) })
}

/// `getAttachedDirection`: the facing on a wall, else down.
fn attached(prop: &dyn Fn(&str) -> Option<String>) -> Dir {
    if prop("wall").as_deref() == Some("true") {
        prop("facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::Down)
    } else {
        Dir::Down
    }
}

fn add(p: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

/// `updatePitch`, from the shapes of the extensions above (bottom first).
pub fn pitch_of(shapes: &[&str]) -> i32 {
    let mut pitch = 0;
    for shape in shapes {
        if pitch > 24 {
            break;
        }
        if *shape == "single" {
            return pitch + 1;
        }
        pitch += 2;
    }
    pitch.min(26)
}

fn extension_shapes(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 1..=13 {
        let at = add(pos, [0, i, 0]);
        if level.block(host, at).is_none_or(|b| b.id(host) != EXTENSION) {
            break;
        }
        let shape = level.block_property(host, at, "shape").unwrap_or_default();
        let single = shape == "single";
        out.push(shape);
        if single {
            break;
        }
    }
    out
}

/// `BoilerData.updateTemperature`'s heaters under the tank's controller: any heat at all.
fn heated(host: &dyn Host, level: LevelRef, tank: [i32; 3]) -> bool {
    let Some(part) = crate::fluids::tank::controller_of(host, level, tank) else { return false };
    for x in 0..part.width {
        for z in 0..part.width {
            let at = add(part.pos, [x, -1, z]);
            let Some(block) = level.block(host, at) else { continue };
            if block.id(host) == "create:blaze_burner" {
                if matches!(
                    level.block_property(host, at, "blaze").as_deref(),
                    Some("seething" | "kindled" | "fading" | "smouldering")
                ) {
                    return true;
                }
            } else if host.block_in_tag(block, "create:passive_boiler_heaters") == Some(true)
                && level.block_property(host, at, "lit").as_deref() != Some("false")
            {
                return true;
            }
        }
    }
    false
}

/// The block entity's server tick: pitch, power, and whether it sounds.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let prop = |k: &str| level.block_property(&*host, pos, k);
    let shapes = extension_shapes(&*host, level, pos);
    let pitch = pitch_of(&shapes.iter().map(String::as_str).collect::<Vec<_>>());
    let signal = level.has_neighbor_signal(&*host, pos);
    let powered = prop("powered").as_deref() == Some("true");
    let tank = add(pos, attached(&prop).normal());
    let lit = signal && heated(&*host, level, tank);
    let kinetics = &crate::features::shared().kinetics;
    let dim = level.dimension_id();
    if powered != signal {
        kinetics.set_property_later(dim, pos, "powered", if signal { "true" } else { "false" });
    }
    let nbt = &mut event.entity.nbt;
    let changed = get_i32(nbt, PITCH) != pitch || nbt.get(&PITCH.into()).is_none() || get_bool(nbt, LIT) != lit;
    if changed {
        nbt.insert(PITCH.into(), Tag::Int(pitch));
        nbt.insert(LIT.into(), bool_tag(lit));
        kinetics.sync(dim, pos);
    } else {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

struct Playing {
    sound: Option<SoundRef>,
    size: String,
    volume: f32,
}

/// Whistles the client has drawn, by position, with their sound.
static KNOWN: Mutex<Option<HashMap<[i32; 3], Playing>>> = Mutex::new(None);

pub fn draw(_host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let mut guard = KNOWN.lock().unwrap();
    guard
        .get_or_insert_with(HashMap::new)
        .entry(event.pos)
        .or_insert(Playing { sound: None, size: String::new(), volume: 0.0 });
}

fn loop_sound(size: &str) -> crate::fx::Sound {
    match size {
        "small" => sounds::WHISTLE_HIGH,
        "large" => sounds::WHISTLE_LOW,
        _ => sounds::WHISTLE_MEDIUM,
    }
}

/// `tickAudio` for each known whistle.
pub fn client_tick(host: &mut dyn ClientHost) {
    let mut guard = KNOWN.lock().unwrap();
    let Some(known) = guard.as_mut() else { return };
    let level = host.level(host.dimension());
    let eye = host.camera().map(|c| [c.position[0], c.position[1] + f64::from(c.eye_height), c.position[2]]);
    known.retain(|pos, p| {
        let data: Option<Compound> =
            level.and_then(|l| host.block_entity(l, *pos)).and_then(|e| e.data(&*host));
        let centre = pos.map(|v| f64::from(v) + 0.5);
        let distance = eye.map_or(0.0, |e| {
            ((e[0] - centre[0]).powi(2) + (e[1] - centre[1]).powi(2) + (e[2] - centre[2]).powi(2)).sqrt()
        });
        let alive = data.is_some() && distance < 96.0;
        let lit = alive && data.as_ref().is_some_and(|d| get_bool(d, LIT));
        let size = level
            .and_then(|l| l.block_property(&*host, *pos, "size"))
            .unwrap_or_else(|| "medium".to_owned());
        if lit {
            let pitch = 2f32.powf(-(data.as_ref().map_or(0, |d| get_i32(d, PITCH)) as f32) / 12.0);
            let stopped = p.sound.is_none_or(|s| s.state(&*host) == Some(mod_api::SoundState::Stopped));
            if stopped || p.size != size {
                if let Some(s) = p.sound.take() {
                    s.stop(&*host);
                }
                let sound = loop_sound(&size);
                let play = SoundPlay::at(sound.id, SoundSource::Records, centre)
                    .with_volume(0.05)
                    .with_pitch(pitch)
                    .looping(0);
                p.sound = host.play_local_sound(&play, 0);
                p.volume = 0.05;
                p.size = size.clone();
                let max = ((64.0 - distance) / 64.0).clamp(0.0, 1.0) as f32;
                let chiff = if size == "small" { pitch + 0.75 } else { pitch };
                crate::fx::play_local(host, sounds::WHISTLE_CHIFF, centre, max * 0.175, chiff);
            }
            if let Some(s) = p.sound {
                let next = (p.volume + 0.25).min(1.0);
                if next != p.volume {
                    s.fade(&*host, next, 1);
                    p.volume = next;
                }
                s.set_pitch(&*host, pitch);
            }
        } else if let Some(s) = p.sound.take() {
            // Fades out at .25 a tick.
            s.fade(&*host, 0.0, (p.volume / 0.25).ceil().max(1.0) as u32);
            p.volume = 0.0;
        }
        alive
    });
}

/// `WhistleBlock.useItemOn` / `WhistleExtenderBlock.useItemOn`: a steam whistle used on a whistle
/// or its extension grows the whistle.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> mod_api::Flow {
    if event.phase != UsePhase::Block {
        return mod_api::Flow::Continue;
    }
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let click = event.click;
    let held = click.stack.filter(|s| s.count() > 0).map(|s| s.item().id(h));
    if held.as_deref() != Some(WHISTLE) {
        return mod_api::Flow::Continue;
    }
    let Some(level) = h.level(click.dimension.key().id()) else { return mod_api::Flow::Continue };
    let Some(id) = level.block(h, click.pos).map(|b| b.id(h)) else { return mod_api::Flow::Continue };
    let mut root = click.pos;
    if id == EXTENSION {
        while level.block(h, root).is_some_and(|b| b.id(h) == EXTENSION) {
            root[1] -= 1;
        }
    } else if id != WHISTLE {
        return mod_api::Flow::Continue;
    }
    if level.block(h, root).is_none_or(|b| b.id(h) != WHISTLE) {
        return mod_api::Flow::Continue;
    }
    if let HostSide::Server(server) = host {
        increment(server, level, root);
    }
    *event.cancellation_result = InteractionResult::Success;
    mod_api::Flow::Cancel
}

fn set(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], text: &str) {
    if let Some(state) = host.block_state_id(text) {
        let _ = level.set_block(
            host,
            pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
    }
}

/// `incrementSize`: the first free block above becomes a single extension, or the top single one
/// turns double; the one below a new extension joins it (`updateShape`: `double_connected`).
fn increment(host: &mut dyn ServerHost, level: LevelRef, root: [i32; 3]) {
    let size = level.block_property(&*host, root, "size").unwrap_or_else(|| "medium".to_owned());
    let mut at = add(root, [0, 1, 0]);
    for i in 1..=6 {
        let is_extension = level.block(&*host, at).is_some_and(|b| b.id(&*host) == EXTENSION);
        if !is_extension {
            let replaceable = level.block(&*host, at).is_none_or(|b| {
                let id = b.id(&*host);
                id == "minecraft:air" || id == "minecraft:cave_air" || id == "minecraft:short_grass"
            });
            if !replaceable {
                return;
            }
            set(host, level, at, &format!("{EXTENSION}[shape=single,size={size}]"));
            let below = add(at, [0, -1, 0]);
            if level.block_property(&*host, below, "shape").as_deref() == Some("double") {
                set(host, level, below, &format!("{EXTENSION}[shape=double_connected,size={size}]"));
            }
            grow_sound(host, level, at, i * 2 - 1);
            return;
        }
        if level.block_property(&*host, at, "shape").as_deref() == Some("single") {
            let above = add(at, [0, 1, 0]);
            let connected = level.block(&*host, above).is_some_and(|b| b.id(&*host) == EXTENSION);
            let shape = if connected { "double_connected" } else { "double" };
            set(host, level, at, &format!("{EXTENSION}[shape={shape},size={size}]"));
            grow_sound(host, level, at, i * 2);
            return;
        }
        at = add(at, [0, 1, 0]);
    }
}

/// The xylophone note and the copper's hit sound at `2^(-step/12)`.
fn grow_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], step: i32) {
    let pitch = 2f32.powf(-step as f32 / 12.0);
    let at = pos.map(|v| f64::from(v) + 0.5);
    // Copper's sound type: volume 1, so (1 + 1) / 2 = 1.
    let _ = level.play_sound(host, "minecraft:block.note_block.xylophone", at, SoundSource::Blocks, 0.25, pitch);
    let _ = level.play_sound(host, "minecraft:block.copper.hit", at, SoundSource::Blocks, 1.0, pitch);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_counts_two_a_double_and_one_for_a_single_top() {
        assert_eq!(pitch_of(&[]), 0);
        assert_eq!(pitch_of(&["single"]), 1);
        assert_eq!(pitch_of(&["double"]), 2);
        assert_eq!(pitch_of(&["double_connected", "single"]), 3);
        assert_eq!(pitch_of(&["double_connected"; 13]), 26);
    }
}
