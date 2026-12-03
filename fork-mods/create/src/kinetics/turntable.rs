//! The turntable (`TurntableBlock.entityInside`): what stands on a turning table turns with it,
//! `rpm * 0.3` degrees a tick, mobs' heads and bodies included (`setYHeadRot`).
//!
//! Players are turned on their own client in Create (`TurntableHandler`); the mod API has no
//! client call that turns the local player's view, so players aren't turned yet.

use mod_api::{LevelRef, ServerHost};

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
