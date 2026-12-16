//! The redstone contact (`RedstoneContactBlock`, `ContactMovementBehaviour`): powered while
//! another contact faces it, face to face; a contraption carrying one powers each contact it
//! passes.

use mod_api::{BlockUpdateFlags, Compound, Host, LevelRef, ServerHost, Tag};


use crate::features::ActorTick;
use crate::kinetics::geometry::Dir;
use crate::redstone::state;

const LAST_CONTACT: &str = "lastContact";

/// `hasValidContact`: the block `direction` of `pos` is a contact (or an elevator contact)
/// facing back.
pub fn has_valid_contact(host: &dyn Host, level: LevelRef, pos: [i32; 3], direction: Dir) -> bool {
    let n = direction.normal();
    let other = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    let Some(block) = level.block(host, other).map(|b| b.id(host)) else {
        return false;
    };
    matches!(block.as_str(), "create:redstone_contact" | "create:elevator_contact")
        && level.block_property(host, other, "facing").and_then(|f| Dir::parse(&f)) == Some(direction.opposite())
}

/// `tick` (and `updateShape`): `powered` follows the contact in front.
pub fn update(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some("create:redstone_contact") {
        return;
    }
    let Some(s) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(facing) = state::prop(&*host, s, "facing").and_then(|f| Dir::parse(&f)) else {
        return;
    };
    let valid = has_valid_contact(&*host, level, pos, facing);
    let powered = state::prop(&*host, s, "powered").as_deref() == Some("true");
    if powered != valid
        && let Some(new) = state::with_bool(&*host, s, "powered", valid)
    {
        let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
}

fn read_pos(data: &Compound) -> Option<[i32; 3]> {
    match data.get(&LAST_CONTACT.into()) {
        Some(Tag::IntArray(a)) if a.len() == 3 => Some([a[0], a[1], a[2]]),
        _ => None,
    }
}

/// `deactivateLastVisitedContact`: the contact it last powered checks again.
fn deactivate(host: &mut dyn ServerHost, level: LevelRef, data: &mut Compound) {
    if let Some(last) = read_pos(data) {
        data.remove(&LAST_CONTACT.into());
        update(host, level, last);
    }
}

/// `ContactMovementBehaviour.visitNewPosition`.
pub fn actor_tick(host: &mut dyn ServerHost, ctx: &mut ActorTick<'_>) {
    if !ctx.visit {
        return;
    }
    if ctx.first {
        ctx.first = false;
        return;
    }
    deactivate(host, ctx.level, ctx.data);
    let pos = ctx.grid;
    let level = ctx.level;
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some("create:redstone_contact") {
        return;
    }
    // The carried contact's facing, turned with the contraption.
    let facing = rotated(ctx);
    if level.block_property(&*host, pos, "facing").and_then(|f| Dir::parse(&f)) != Some(facing.opposite()) {
        return;
    }
    if let Some(s) = level.block_state(&*host, pos)
        && let Some(new) = state::with_bool(&*host, s, "powered", true)
    {
        let _ = level.set_block(host, pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    ctx.data.insert(LAST_CONTACT.into(), Tag::IntArray(pos.to_vec()));
}

/// The direction the carried contact faces now (`context.rotation.apply(facing)`, then
/// `Direction.getNearest`): its facing turned with the contraption (a bearing, a cart).
fn rotated(ctx: &ActorTick<'_>) -> Dir {
    let n = ctx.facing.normal().map(f64::from);
    let v = mod_api::quaternion_rotate(ctx.info.pose.rotation, n);
    let dot = |d: &Dir| {
        let m = d.normal();
        v[0] * f64::from(m[0]) + v[1] * f64::from(m[1]) + v[2] * f64::from(m[2])
    };
    Dir::ALL.into_iter().max_by(|a, b| dot(a).total_cmp(&dot(b))).unwrap_or(ctx.facing)
}
