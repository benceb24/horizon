//! The wind a player hears in a fan's current (`AirCurrent.Client`, `AirCurrentSound`): while the
//! local player stands in a running fan's stream, the elytra's rushing loops at the listener,
//! fading in 0.05 a tick up to a volume by the fan's speed and pitched by how fast the player
//! moves; out of every stream it fades out 0.05 a tick and stops. Creative players are left out,
//! as the fan's push leaves them (`processing::fan`: Create skips creative flyers, the port can't
//! read flying).

use std::sync::Mutex;

use mod_api::{ClientHost, SoundPlay, SoundRef, SoundSource};

use super::air_flow::Fan;

/// The looping sound and its volume.
static FLYING: Mutex<Option<(SoundRef, f32)>> = Mutex::new(None);

/// `AirCurrent.bounds`: the blocks of the current in front of the fan (`kinds.len()` of them).
fn in_current(pos: [i32; 3], fan: &Fan, lo: [f64; 3], hi: [f64; 3]) -> bool {
    let n = fan.kinds.len() as i32;
    let (a, b) = ([pos[0] + fan.dir[0], pos[1] + fan.dir[1], pos[2] + fan.dir[2]], [pos[0] + fan.dir[0] * n, pos[1] + fan.dir[1] * n, pos[2] + fan.dir[2] * n]);
    (0..3).all(|i| {
        let (min, max) = (f64::from(a[i].min(b[i])), f64::from(a[i].max(b[i]) + 1));
        lo[i] < max && hi[i] > min
    })
}

/// Every client tick, with the running fans the client knows: (position, current, speed).
pub fn tick(host: &mut dyn ClientHost, fans: &[([i32; 3], Fan, f32)]) {
    let Some(player) = host.local_player() else { return };
    let entity = player.entity();
    let caught = if player.is_creative(&*host) == Some(true) {
        None
    } else {
        entity.position(&*host).and_then(|at| {
            // The player's box: 0.6 wide, 1.8 tall.
            let (lo, hi) = ([at[0] - 0.3, at[1], at[2] - 0.3], [at[0] + 0.3, at[1] + 1.8, at[2] + 0.3]);
            fans.iter().filter(|(p, f, s)| *s != 0.0 && in_current(*p, f, lo, hi)).map(|(_, _, s)| s.abs()).reduce(f32::max)
        })
    };
    let mut flying = FLYING.lock().unwrap();
    match caught {
        Some(speed) => {
            // `enableClientPlayerSound`.
            let max = (speed / 128.0 * 0.4).clamp(0.01, 0.4);
            let v = entity.velocity(&*host).unwrap_or([0.0; 3]);
            let pitch = ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * 0.5).clamp(0.5, 2.0) as f32;
            let stopped = flying.is_none_or(|(s, _)| s.state(&*host) == Some(mod_api::SoundState::Stopped));
            if stopped {
                let mut play = SoundPlay::at("minecraft:item.elytra.flying", SoundSource::Blocks, [0.0; 3]).with_volume(0.01).with_pitch(pitch).looping(0);
                play.relative = true;
                *flying = host.play_local_sound(&play, 0).map(|s| (s, 0.01));
                super::probe::client_sound("minecraft:item.elytra.flying");
            }
            if let Some((s, volume)) = flying.as_mut() {
                let _ = s.set_pitch(&*host, pitch);
                let next = max.min(*volume + 0.05);
                if next != *volume {
                    *volume = next;
                    let _ = s.fade(&*host, next, 1);
                }
            }
        }
        None => {
            // `tickClientPlayerSounds`: fade out, then stop.
            if let Some((s, volume)) = flying.as_mut() {
                *volume = (*volume - 0.05).max(0.0);
                if *volume == 0.0 {
                    let _ = s.stop(&*host);
                    *flying = None;
                } else {
                    let _ = s.fade(&*host, *volume, 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_covers_the_blocks_in_front_of_the_fan() {
        let fan = Fan { dir: [1, 0, 0], pushing: true, kinds: vec![None; 4] };
        // A player standing two blocks east of a fan at the origin is in it; one behind it isn't.
        assert!(in_current([0, 0, 0], &fan, [2.2, 0.0, 0.2], [2.8, 1.8, 0.8]));
        assert!(!in_current([0, 0, 0], &fan, [-1.8, 0.0, 0.2], [-1.2, 1.8, 0.8]));
        assert!(!in_current([0, 0, 0], &fan, [5.2, 0.0, 0.2], [5.8, 1.8, 0.8]));
    }
}
