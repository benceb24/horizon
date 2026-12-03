//! The turntable (`TurntableBlock.entityInside`): what stands on a turning table turns with it,
//! `rpm * 0.3` degrees a tick, mobs' heads and bodies included (`setYHeadRot`).
//!
//! Players are turned on their own client (`TurntableHandler.gameRenderFrame`): [`client_frame`]
//! turns the local player's view each frame (`ClientHost::set_local_rotation`).

use mod_api::{ClientHost, LevelRef, ServerHost};

pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], rpm: f32) {
    let speed = rpm * 3.0 / 10.0;
    if speed == 0.0 {
        return;
    }
    let (x, y, z) = (pos[0] as f64, pos[1] as f64, pos[2] as f64);
    let entities = level
        .entities_in(&*host, [x, y + 0.5, z], [x + 1.0, y + 0.75, z + 1.0])
        .unwrap_or_default();
    for e in entities {
        if e.kind(&*host).map(|k| k.id(&*host)).as_deref() == Some("minecraft:player") {
            continue;
        }
        if e.on_ground(&*host) != Some(true) {
            continue;
        }
        if e.velocity(&*host).is_some_and(|v| v[1] > 0.0) {
            continue;
        }
        let Some(at) = e.position(&*host) else { continue };
        if at[1] < y + 0.5 {
            continue;
        }
        let Some([yaw, pitch]) = e.rotation(&*host) else { continue };
        let head = e.head_yaw(&*host).unwrap_or(yaw);
        let _ = e.set_head_yaw(host, head - speed);
        let _ = e.set_rotation(host, yaw - speed, pitch);
    }
}

/// `TurntableHandler.gameRenderFrame`: the local player standing on a turning table turns with
/// it, `speed * 2/3` degrees a tick scaled by the frame's time in ticks and its partial tick (as
/// Create does), slower off its middle (`(0.5 - distance) * 2` beyond a quarter block).
pub fn client_frame(host: &mut dyn ClientHost, frame_ticks: f32, partial: f32) {
    if host.is_paused() {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let entity = player.entity();
    let Some(at) = entity.position(&*host) else { return };
    // `getOnPos`: the block 0.2 under the feet.
    let pos = [at[0].floor() as i32, (at[1] - 0.2).floor() as i32, at[2].floor() as i32];
    let Some(level) = player.level(&*host) else { return };
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some("create:turntable") {
        return;
    }
    // `onGround`: the feet on its top (the table is half a block high); a jump leaves it.
    if (at[1] - (pos[1] as f64 + 0.5)).abs() > 1e-3 {
        return;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else {
        return;
    };
    let mut speed = super::world::get_f32(&data, super::world::SPEED) * (2.0 / 3.0) * frame_ticks;
    if speed == 0.0 {
        return;
    }
    let offset = [
        at[0] - (pos[0] as f64 + 0.5),
        at[1] - (pos[1] as f64 + 0.5),
        at[2] - (pos[2] as f64 + 0.5),
    ];
    let distance = (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]).sqrt();
    if distance > 0.25 {
        speed *= ((0.5 - distance) * 2.0).clamp(0.0, 1.0) as f32;
    }
    let turn = speed * partial;
    let Some([yaw, pitch]) = entity.rotation(&*host) else { return };
    let _ = host.set_local_rotation(yaw - turn, pitch);
}
