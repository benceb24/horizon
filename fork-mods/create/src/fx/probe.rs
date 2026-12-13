//! Counts of the sounds and particles the port's effects make, for the in-game check (`p1`):
//! sounds are counted by id as they reach the client (`play_level_sound_at_position`, so a sound
//! the server never sent isn't counted), particles by type where the port sends or adds them.
//! `/c fx counts` prints the server's particle counts, the client command `fxcount` the client's
//! sounds and particles; `/c fx reset` and `fxcount reset` clear them. Sounds can't be heard on the
//! test server (`HORIZON_NO_AUDIO`), so this is how a check sees them.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{ClientHost, Flow, ServerHost, Text};

#[derive(Default)]
struct Counts {
    sounds: BTreeMap<String, u32>,
    particles: BTreeMap<String, u32>,
}

/// The server's and the client's counts, apart (one wasm instance may run both halves).
static SERVER: Mutex<Option<Counts>> = Mutex::new(None);
static CLIENT: Mutex<Option<Counts>> = Mutex::new(None);
/// The number of the client's next count line.
static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn bump(side: &Mutex<Option<Counts>>, sound: bool, id: &str) {
    let mut guard = side.lock().unwrap();
    let counts = guard.get_or_insert_with(Counts::default);
    let map = if sound { &mut counts.sounds } else { &mut counts.particles };
    // Bounded: only Create's own sounds and the particle types the port uses are counted.
    if map.len() < 512 || map.contains_key(id) {
        *map.entry(id.to_owned()).or_insert(0) += 1;
    }
}

/// A particle the server sent (`ServerLevel.sendParticles`), `n` of them.
pub fn server_particle(id: &str, n: i32) {
    for _ in 0..n.max(1) {
        bump(&SERVER, false, id);
    }
}

/// A sound the server played (the vanilla events Create plays, `machines::vanilla_sound`).
pub fn server_sound(id: &str) {
    bump(&SERVER, true, id);
}

/// A particle a client added.
pub fn client_particle(id: &str) {
    bump(&CLIENT, false, id);
}

/// A sound that reached this client, by event id (vanilla ones too: Create plays some, such as
/// the blaze burner's `entity.blaze.shoot`; bounded like the rest).
pub fn client_sound(id: &str) {
    bump(&CLIENT, true, id);
}

fn line(counts: &Option<Counts>) -> String {
    let Some(c) = counts else { return "sounds{} particles{}".to_owned() };
    let join = |m: &BTreeMap<String, u32>| m.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",");
    format!("sounds{{{}}} particles{{{}}}", join(&c.sounds), join(&c.particles))
}

pub fn register_commands(event: &mut mod_api::RegisterCommandsEvent<'_>) {
    for root in ["create", "c"] {
        event.commands.extend([
            mod_api::Command::op(&format!("{root} fx counts"), 2),
            mod_api::Command::op(&format!("{root} fx reset"), 2),
        ]);
    }
}

pub fn run_command(host: &mut dyn ServerHost, event: &mut mod_api::RunModCommandEvent<'_>) -> Flow {
    let lits: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    match lits.as_slice() {
        ["create" | "c", "fx", "counts"] => {
            let text = format!("fx server {}", line(&SERVER.lock().unwrap()));
            let _ = host.commands().feedback(Text::literal(text));
            Flow::Cancel
        }
        ["create" | "c", "fx", "reset"] => {
            *SERVER.lock().unwrap() = None;
            let _ = host.commands().feedback(Text::literal("fx server reset".to_owned()));
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

/// The client command `fxcount [reset]` (`command` hook).
pub fn client_command(host: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> Flow {
    let text = match event.command.trim() {
        // Numbered, so a reader can tell this answer from an older one still in the chat.
        "fxcount" => format!("fx client #{} {}", SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed), line(&CLIENT.lock().unwrap())),
        "fxcount reset" => {
            *CLIENT.lock().unwrap() = None;
            "fx client reset".to_owned()
        }
        _ => return Flow::Continue,
    };
    let _ = host.chat_line(Text::literal(text));
    Flow::Cancel
}
