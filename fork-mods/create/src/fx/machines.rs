//! The sounds and particles of the machines, played on the server where Create plays them on
//! the server, and sent from the server where Create's client spawns them from synced data
//! (`particleItems`, `playEvent`, the mixer's and millstone's per-tick spill): each particle is
//! sent alone (`sendParticles` with a count of 0 carries its exact velocity), so it moves as
//! Create's does. Machines call these with one line; the rules live here.

use mod_api::{BlockState, FluidStack, Host, HostBlockStates, ItemStack, LevelRef, ParticleOptions, ServerHost, SoundSource};

use super::rand::{self, add, centre, mul, normalize, offset, rotate_y, scale, sub};
use super::{probe, sounds};

/// A particle to send: the type's id (for the counts), its options and, for block crumbs, the
/// block state.
pub struct P {
    pub id: &'static str,
    pub options: ParticleOptions,
    pub state: Option<BlockState>,
}

/// A plain vanilla particle the port asked for (`fx::PARTICLES`).
pub fn vanilla(id: &'static str) -> Option<P> {
    Some(P { id, options: super::options(id)?, state: None })
}

/// `new ItemParticleOption(ParticleTypes.ITEM, stack)`.
pub fn item(stack: &ItemStack) -> Option<P> {
    let mut options = super::options("minecraft:item")?;
    options.item_stack = Some(stack.clone());
    Some(P { id: "minecraft:item", options, state: None })
}

/// `new BlockParticleOption(ParticleTypes.BLOCK, state)`.
pub fn block(state: BlockState) -> Option<P> {
    Some(P { id: "minecraft:block", options: super::options("minecraft:block")?, state: Some(state) })
}

/// A block item's block crumbs, else the item's (`SawBlockEntity.spawnParticles`,
/// `CrushingWheelControllerBlockEntity.spawnParticles`).
pub fn block_or_item(host: &dyn Host, stack: &ItemStack) -> Option<P> {
    let placed = host.item_block(stack.item()).and_then(|b| host.block_state_default(b));
    match placed {
        Some(state) if host.block_state_string(state).as_deref() != Some("minecraft:air") => block(state),
        _ => item(stack),
    }
}

/// `FluidFX.getFluidParticle`: Create's `FluidStackParticle` draws a corner of the fluid's still
/// texture, tinted, falling; the port sends the block crumbs of the fluid's block, which the
/// client draws from that same texture and tint. A fluid without a block (milk, potions, tea)
/// falls back to a dust of its colour.
pub fn fluid(host: &dyn Host, stack: &FluidStack) -> Option<P> {
    let id = crate::fluids::fluid_id(host, stack)?;
    let still = crate::fluids::still_id(&id);
    if let Some(state) = host.block_state_id(&still) {
        return block(state);
    }
    let rgb = match still.as_str() {
        "create:tea" => [0.45, 0.27, 0.12],
        "create:potion" => [0.6, 0.2, 0.8],
        _ => [0.95, 0.95, 0.95],
    };
    let key = super::particle("minecraft:dust")?;
    Some(P { id: "minecraft:dust", options: ParticleOptions::dust(key, rgb, 1.0), state: None })
}

/// One particle at `at` moving at `velocity` (`addParticle`), for the players near it.
pub fn send(host: &mut dyn ServerHost, level: LevelRef, p: &P, at: [f64; 3], velocity: [f64; 3]) {
    if level.send_particles(host, &p.options, p.state, at, velocity, 1.0, 0) {
        probe::server_particle(p.id, 1);
    }
}

/// `count` particles scattered about `at` (`sendParticles` with a count).
pub fn scatter(host: &mut dyn ServerHost, level: LevelRef, p: &P, at: [f64; 3], spread: [f64; 3], speed: f64, count: i32) {
    if level.send_particles(host, &p.options, p.state, at, spread, speed, count) {
        probe::server_particle(p.id, count);
    }
}

/// A vanilla sound event Create plays (`level.playSound`), counted on the server: vanilla
/// events reach the client by registry number, so the client's count sees only Create's.
fn vanilla_sound(host: &mut dyn ServerHost, level: LevelRef, id: &'static str, at: [f64; 3], source: SoundSource, volume: f32, pitch: f32) {
    if level.play_sound(host, id, at, source, volume, pitch) {
        probe::server_sound(id);
    }
}

fn below(pos: [i32; 3], n: i32) -> [i32; 3] {
    [pos[0], pos[1] - n, pos[2]]
}

fn sound_is(host: &dyn Host, level: LevelRef, pos: [i32; 3], break_sound: &str) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| host.block_states().sound(s))
        .is_some_and(|s| &*s.break_sound == break_sound)
}

// ---- Mechanical press (`PressingBehaviour`, `MechanicalPressBlockEntity`) ----

/// What the press is about to press (`particleItems`), read before the work is done: the
/// depot's or belt's held stack, the stack lying under it. Empty for a basin (read after).
pub fn press_inputs(host: &dyn Host, level: LevelRef, pos: [i32; 3], mode: i32) -> Vec<ItemStack> {
    let under = below(pos, 2);
    match mode {
        1 => {
            if let Some(slots) = crate::processing::depot::read_slots(host, level, under, crate::processing::depot::SLOTS)
                && let Some(held) = slots.get(crate::processing::depot::HELD).cloned().flatten()
            {
                return vec![held];
            }
            let Some((start, _, index)) = crate::logistics::belt::controller_of(host, level, under) else {
                return Vec::new();
            };
            let data = crate::kinetics::world::block_data(host, level, start).unwrap_or_default();
            crate::logistics::belt::read_items(host, &data)
                .into_iter()
                .filter(|t| t.locked && t.pos as i32 == index)
                .map(|t| t.stack)
                .take(1)
                .collect()
        }
        0 => {
            let at = below(pos, 1).map(f64::from);
            let hi = [at[0] + 1.0, at[1] + 1.0, at[2] + 1.0];
            level
                .entities_in(host, at, hi)
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e.on_ground(host).unwrap_or(false))
                .find_map(|e| host.item_entity(e).and_then(|i| i.stack(host)))
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The press head hits (`runningTicks == 120`): its sound, and the pressed items' crumbs
/// (`spawnParticles` on the client from `ParticleItems`). `mode`: 0 in the world, 1 on a belt or
/// depot, 2 on a basin.
pub fn pressed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], mode: i32, speed: f32, inputs: Vec<ItemStack>) {
    rand::mix(pos[0] as u64 ^ (pos[2] as u64) << 20);
    if sound_is(&*host, level, below(pos, 2), "minecraft:block.wool.break") {
        super::play_at_block(host, level, sounds::MECHANICAL_PRESS_ACTIVATION_ON_BELT, pos, 1.0, 1.0);
    } else {
        super::play_at_block(host, level, sounds::MECHANICAL_PRESS_ACTIVATION, pos, 0.5, 0.75 + speed.abs() / 1024.0);
    }
    let inputs = if mode == 2 {
        // `tryProcessInBasin`: what is left in the basin's inputs once the recipe ran.
        crate::processing::depot::read_slots(&*host, level, below(pos, 2), crate::processing::basin::SLOTS)
            .map(|s| s[crate::processing::basin::INPUTS].iter().flatten().cloned().collect())
            .unwrap_or_default()
    } else {
        inputs
    };
    for stack in &inputs {
        let Some(p) = item(stack) else { continue };
        match mode {
            2 => {
                // `makeCompactingParticleEffect`: 20 crumbs thrown up out of the basin.
                let at = centre(below(pos, 2));
                for _ in 0..20 {
                    let m = mul(offset([0.0; 3], 0.175), [1.0, 0.0, 1.0]);
                    send(host, level, &p, at, [m[0], m[1] + 0.25, m[2]]);
                }
            }
            _ => {
                // `makePressingParticleEffect`: 15 crumbs sliding out from under the head.
                let at = if mode == 1 { add(centre(below(pos, 2)), [0.0, 0.5, 0.0]) } else { add(centre(below(pos, 1)), [0.0, -0.25, 0.0]) };
                for _ in 0..15 {
                    let m = mul(offset([0.0; 3], 0.125), [1.0, 0.0, 1.0]);
                    send(host, level, &p, [at[0], at[1] - 0.25, at[2]], [m[0], 0.125, m[2]]);
                }
            }
        }
    }
}

// ---- Mechanical mixer (`MechanicalMixerBlockEntity`) ----

/// A tick of a running mixer with its whisk down (`runningTicks == 20`): the mixing sound
/// (`tickAudio`, every other tick under 65 rpm) and one spilled crumb per stack and fluid in the
/// basin (`renderParticles`).
pub fn mixing(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], speed: f32) {
    let time = level.game_time(&*host).unwrap_or(0);
    if speed.abs() >= 65.0 || time % 2 != 0 {
        super::play_at_block(host, level, sounds::MIXING, pos, 0.75, 1.0);
    }
    let basin = below(pos, 2);
    let mut spill: Vec<P> = Vec::new();
    if let Some(slots) = crate::processing::depot::read_slots(&*host, level, basin, crate::processing::basin::SLOTS) {
        spill.extend(slots.iter().flatten().filter_map(item));
    }
    let fluids = crate::fluids::tanks::read(&*host, level, basin, crate::processing::basin::FLUIDS, crate::processing::basin::TANKS);
    spill.extend(fluids.iter().flatten().filter_map(|f| fluid(&*host, f)));
    for p in spill {
        // `spillParticle`: from a quarter block off the shaft, swept 25° the way it turns.
        let angle = f64::from(rand::f32()) * 360.0;
        let off = rotate_y([0.0, 0.0, 0.25], angle);
        let target = add(rotate_y(off, if speed > 0.0 { 25.0 } else { -25.0 }), [0.0, 0.25, 0.0]);
        let c = add(off, centre(pos));
        let v = offset(sub(target, off), 0.0078125);
        send(host, level, &p, [c[0], c[1] - 1.75, c[2]], v);
    }
}

/// The mixer starts mixing a recipe (`processingTicks` set): the whirlpool when the basin holds
/// fluids.
pub fn mixing_started(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], speed: f32) {
    let fluids = crate::fluids::tanks::read(&*host, level, below(pos, 2), crate::processing::basin::FLUIDS, crate::processing::basin::TANKS);
    if fluids.iter().any(Option::is_some) {
        let pitch = if speed.abs() < 65.0 { 0.75 } else { 1.5 };
        vanilla_sound(host, level, "minecraft:block.bubble_column.whirlpool_ambient", centre(pos), SoundSource::Blocks, 0.75, pitch);
    }
}

// ---- Mechanical saw (`SawBlockEntity`) ----

/// The saw cut its item (`playEvent`): the wood or stone cut sound and 10 crumbs.
pub fn saw_cut(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: &ItemStack) {
    let wood = host
        .item_block(stack.item())
        .and_then(|b| host.block_state_default(b))
        .and_then(|s| host.block_states().sound(s))
        .is_some_and(|s| &*s.break_sound == "minecraft:block.wood.break");
    let sound = if wood { sounds::SAW_ACTIVATE_WOOD } else { sounds::SAW_ACTIVATE_STONE };
    super::play_at_block(host, level, sound, pos, 3.0, 1.0);
    let Some(p) = block_or_item(&*host, stack) else { return };
    let at = add(centre(pos), [0.0, 0.3125, 0.0]);
    for _ in 0..10 {
        let m = offset([0.0, 0.25, 0.0], 0.125);
        // Create passes `m.y` twice (`m.x, m.y, m.y`).
        send(host, level, &p, at, [m[0], m[1], m[1]]);
    }
}

/// A tick of the saw working an item (`spawnParticles`): one crumb flying off the way the item
/// moves. `movement` is `getItemMovementVec`; `remaining`, `duration` and `applied` the
/// inventory's.
pub fn sawing(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: &ItemStack, movement: [i32; 3], remaining: f32, duration: f32, applied: bool) {
    let Some(p) = block_or_item(&*host, stack) else { return };
    let speed = if p.id == "minecraft:block" { 1.0 } else { 0.125 };
    let mut off = if duration != 0.0 { remaining / duration } else { 0.0 };
    off /= 2.0;
    if applied {
        off -= 0.5;
    }
    let v = movement.map(f64::from);
    let c = centre(pos);
    let at = [c[0] - v[0] * f64::from(off), c[1] + 0.45, c[2] - v[2] * f64::from(off)];
    send(host, level, &p, at, [-v[0] * speed, f64::from(rand::f32()) * speed, -v[2] * speed]);
}

// ---- Millstone and crushing wheels ----

/// A tick of the millstone grinding (`MillstoneBlockEntity.spawnParticles`): one crumb swept
/// around the stone.
pub fn milling(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], speed: f32, input: &ItemStack) {
    let Some(p) = item(input) else { return };
    let angle = f64::from(rand::f32()) * 360.0;
    let off = rotate_y([0.0, 0.0, 0.5], angle);
    let target = rotate_y(off, if speed > 0.0 { 25.0 } else { -25.0 });
    let c = add(off, centre(pos));
    send(host, level, &p, c, offset(sub(target, off), 0.0078125));
}

/// A tick of the crushing wheels working an item (`CrushingWheelControllerBlockEntity
/// .spawnParticles`): 4 crumbs anywhere in the gap, standing still.
pub fn crushing(host: &mut dyn ServerHost, level: LevelRef, gap: [i32; 3], stack: Option<&ItemStack>) {
    let Some(p) = stack.and_then(|s| block_or_item(&*host, s)) else { return };
    let g = gap.map(f64::from);
    for _ in 0..4 {
        let at = [g[0] + f64::from(rand::f32()), g[1] + f64::from(rand::f32()), g[2] + f64::from(rand::f32())];
        send(host, level, &p, at, [0.0; 3]);
    }
}

// ---- Blaze burner (`BlazeBurnerBlockEntity`) ----

/// The burner took fuel (`tryUpdateFuel`): the blaze's shot sound (and its ambient one when the
/// heat changed) and a ring of 20 flames (`spawnParticleBurst`, soul flames for special fuel).
pub fn burner_fed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], special: bool, heat_changed: bool) {
    let c = centre(pos);
    vanilla_sound(host, level, "minecraft:entity.blaze.shoot", c, SoundSource::Blocks, 0.125 + rand::f32() * 0.125, 0.75 - rand::f32() * 0.25);
    if heat_changed {
        vanilla_sound(host, level, "minecraft:entity.blaze.ambient", c, SoundSource::Blocks, 0.125 + rand::f32() * 0.125, 1.15 - rand::f32() * 0.25);
    }
    let Some(p) = vanilla(if special { "minecraft:soul_fire_flame" } else { "minecraft:flame" }) else { return };
    for _ in 0..20 {
        let o = normalize(mul(offset([0.0; 3], 0.5), [1.0, 0.25, 1.0]));
        let at = add(add(c, scale(o, 0.5 + rand::f64() * 0.125)), [0.0, 0.125, 0.0]);
        send(host, level, &p, at, scale(o, 0.03125));
    }
}

// ---- Spout (`SpoutBlockEntity`) ----

/// The spout starts filling an item (`processingTicks = 20`).
pub fn spout_start(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    super::play_at_block(host, level, sounds::SPOUTING, pos, 0.75, 0.9 + 0.2 * rand::f32());
}

/// A tick of the spout pouring (`processingTicks >= 8`): a drop falling from its nozzle.
pub fn spout_pouring(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: &FluidStack) {
    let Some(p) = fluid(&*host, stack) else { return };
    let c = centre(pos);
    send(host, level, &p, [c[0], c[1] - 0.5, c[2]], [0.0, -0.1, 0.0]);
}

/// The item got its fluid (`spawnSplash`): 20 drops bouncing off it.
pub fn spout_splash(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: &FluidStack) {
    let Some(p) = fluid(&*host, stack) else { return };
    let c = centre(pos);
    for _ in 0..20 {
        let m = offset([0.0; 3], 0.125);
        send(host, level, &p, [c[0], c[1] - 1.6875, c[2]], [m[0], m[1].abs(), m[2]]);
    }
}

// ---- Pipes (`PipeConnection`, `FluidFX`) ----

/// A tick of fluid pouring out of (or into) an open pipe end (`spawnPouringLiquid`, one drop).
/// `side` points out of the pipe at `pos`.
pub fn pipe_pouring(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: [i32; 3], stack: &FluidStack, inbound: bool) {
    let Some(p) = fluid(&*host, stack) else { return };
    let d = side.map(f64::from);
    let plane = d.map(|v| if v == 0.0 { 1.0 } else { 0.0 });
    let rim = 0.265625f32;
    let vec = add(mul(offset([0.0; 3], rim * 0.75), plane), scale(d, 0.5 + f64::from(rand::f32() / 4.0)));
    let mut m = scale(vec, 0.25);
    let c = centre(pos);
    let mut at = add(vec, c);
    if inbound {
        at = add(at, m);
        m = scale(sub(add(c, scale(d, 0.5)), at), 0.0625);
    }
    send(host, level, &p, [at[0], at[1] - 0.0625, at[2]], m);
}

/// `PipeConnection.tickFlowProgress` on the client, for a flow out of (or into) an open end:
/// one pouring drop a tick. `out` is the block the end opens to.
pub fn pipe_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], out: [i32; 3], flow: Option<(FluidStack, bool)>) {
    if let Some((stack, inbound)) = flow
        && stack.amount > 0
    {
        let side = [out[0] - pos[0], out[1] - pos[1], out[2] - pos[2]];
        pipe_pouring(host, level, pos, side, &stack, inbound);
    }
}

// ---- Fans (`FanProcessingType.spawnProcessingParticles`) ----

/// A tick of an item being processed in a fan's air (`spawnProcessingParticles`, 1 in 8).
pub fn fan_processing(host: &mut dyn ServerHost, level: LevelRef, kind: crate::processing::fan::Kind, at: [f64; 3]) {
    use crate::processing::fan::Kind;
    if rand::int(8) != 0 {
        return;
    }
    match kind {
        Kind::Blasting => {
            if let Some(p) = vanilla("minecraft:large_smoke") {
                send(host, level, &p, [at[0], at[1] + 0.25, at[2]], [0.0, 0.0625, 0.0]);
            }
        }
        Kind::Haunting => {
            let o = scale(normalize(mul(offset([0.0; 3], 1.0), [1.0, 0.05, 1.0])), 0.15);
            let at = add(at, o);
            if let Some(p) = vanilla("minecraft:soul_fire_flame") {
                send(host, level, &p, [at[0], at[1] + 0.45, at[2]], [0.0; 3]);
            }
            if rand::int(2) == 0
                && let Some(p) = vanilla("minecraft:smoke")
            {
                send(host, level, &p, [at[0], at[1] + 0.25, at[2]], [0.0; 3]);
            }
        }
        Kind::Smoking => {
            if let Some(p) = vanilla("minecraft:poof") {
                send(host, level, &p, [at[0], at[1] + 0.25, at[2]], [0.0, 0.0625, 0.0]);
            }
        }
        Kind::Splashing => {
            // `new Color(0x0055FF)` dust and a spit, each a little off the item.
            let jitter = || f64::from((rand::f32() - 0.5) * 0.5);
            if let Some(key) = super::particle("minecraft:dust") {
                let p = P { id: "minecraft:dust", options: ParticleOptions::dust(key, [0.0, 85.0 / 255.0, 1.0], 1.0), state: None };
                send(host, level, &p, [at[0] + jitter(), at[1] + 0.5, at[2] + jitter()], [0.0, 0.125, 0.0]);
            }
            if let Some(p) = vanilla("minecraft:spit") {
                send(host, level, &p, [at[0] + jitter(), at[1] + 0.5, at[2] + jitter()], [0.0, 0.125, 0.0]);
            }
        }
    }
}

// ---- Mechanical crafter (`MechanicalCrafterBlockEntity`) ----

/// An exporting crafter handed its grid on: pitch by the size of the grid it now makes.
pub fn crafter_click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], grid: usize) {
    super::play_at_block(host, level, sounds::CRAFTER_CLICK, pos, 1.0, grid as f32 / 16.0 + 0.5);
}

/// A crafting tick, countdown 2000 → 0: crits while past half (`progress > 0.5`), and at half
/// the click, the craft sound and ten crumbs of the result from the front (Create's client
/// spawns these once `progress < 0.5` with the result in the grid).
pub fn crafting(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], before: i32, after: i32, result: Option<&ItemStack>) {
    let Some(facing) = level.block_property(&*host, pos, "facing").and_then(|f| crate::kinetics::geometry::Dir::parse(&f)) else {
        return;
    };
    let n = facing.normal().map(f64::from);
    let plane = n.map(|v| if v == 0.0 { 1.0 } else { 0.0 });
    let front = add(centre(pos), scale(n, 0.65));
    let progress = before as f64 / 2000.0;
    if progress > 0.5
        && let Some(p) = vanilla("minecraft:crit")
    {
        let at = add(front, scale(normalize(mul(offset([0.0; 3], 0.125), plane)), progress * 0.5));
        send(host, level, &p, at, [0.0; 3]);
    }
    if before >= 1000 && after < 1000 {
        super::play_at_block(host, level, sounds::CRAFTER_CLICK, pos, 1.0, 2.0);
        super::play_at_block(host, level, sounds::CRAFTER_CRAFT, pos, 1.0, 1.0);
        if let Some(p) = result.and_then(item) {
            for _ in 0..10 {
                let r = scale(normalize(mul(offset([0.0; 3], 0.125), plane)), 0.25);
                send(host, level, &p, add(front, r), scale(r, 0.35));
            }
        }
    }
}

// ---- Contraptions ----

/// A bearing, piston or gantry carriage assembled (`CONTRAPTION_ASSEMBLE.playOnServer`).
pub fn contraption_assembled(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    super::play_at_block(host, level, sounds::CONTRAPTION_ASSEMBLE, pos, 1.0, 1.0);
}

/// Any contraption put down (`AbstractContraptionEntity.disassemble`, at the entity's block: the
/// anchor).
pub fn contraption_disassembled(host: &mut dyn ServerHost, level: LevelRef, report: &mod_api::DisassemblyReport) {
    super::play_at_block(host, level, sounds::CONTRAPTION_DISASSEMBLE, report.anchor, 1.0, 1.0);
}

/// A bearing or piston put its contraption down: the entity's sound and the block entity's own
/// (`MechanicalBearingBlockEntity`/`MechanicalPistonBlockEntity.disassemble` play it again; the
/// port plays both at the anchor, a block from the bearing).
pub fn controlled_disassembled(host: &mut dyn ServerHost, level: LevelRef, report: &mod_api::DisassemblyReport) {
    contraption_disassembled(host, level, report);
    contraption_disassembled(host, level, report);
}

// ---- Smaller machines ----

/// A funnel moved an item (`FunnelBlockEntity.flap`, `FunnelFlapPacket`).
pub fn funnel_flap(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    super::play_at_block(host, level, sounds::FUNNEL_FLAP, pos, 1.0, 1.0);
}

/// A funnel took items from the world: `AbstractFunnelBlock` flaps inward only when it has a
/// flap (`hasFlap`: facing sideways).
pub fn funnel_collected(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], facing: crate::kinetics::geometry::Dir, moved: bool) {
    if moved && !matches!(facing, crate::kinetics::geometry::Dir::Up | crate::kinetics::geometry::Dir::Down) {
        funnel_flap(host, level, pos);
    }
}

/// A tick of a hand crank being turned (`HandCrankBlockEntity.tickAudio`: every 10 ticks).
pub fn cranking(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], in_use: i32) {
    if level.game_time(&*host).unwrap_or(0) % 10 != 0 || in_use <= 0 {
        return;
    }
    super::play_at_block(host, level, sounds::CRANKING, pos, in_use as f32 / 2.5, 0.65 + (10 - in_use) as f32 / 10.0);
}

/// `IWrenchable.playRotateSound`.
pub fn wrench_rotate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    super::play_at_block(host, level, sounds::WRENCH_ROTATE, pos, 1.0, rand::f32() + 0.5);
}

/// `IWrenchable.playRemoveSound`.
pub fn wrench_remove(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    super::play_at_block(host, level, sounds::WRENCH_REMOVE, pos, 1.0, rand::f32() * 0.5 + 0.5);
}

/// A deployer polished an item with sandpaper (`DeployerHandler`: 0.25; on a belt,
/// `BeltDeployerCallbacks`: 0.35).
pub fn deployer_sanding(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], on_belt: bool) {
    super::play_at_block(host, level, sounds::SANDING_SHORT, pos, if on_belt { 0.35 } else { 0.25 }, 1.0);
}

/// `BeltDeployerCallbacks.activate`: the hand used up breaks, the item is picked up, and a
/// sand paper polish sands.
pub fn belt_deployed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], emptied: bool, sanding: bool) {
    let c = centre(pos);
    if emptied {
        vanilla_sound(host, level, "minecraft:entity.item.break", c, SoundSource::Blocks, 0.25, 1.0);
    }
    vanilla_sound(host, level, "minecraft:entity.item.pickup", c, SoundSource::Blocks, 0.25, 0.75);
    if sanding {
        deployer_sanding(host, level, pos, true);
    }
}

/// `DENY.playOnServer(player.level(), player.blockPosition())`.
pub fn deny_for(host: &mut dyn ServerHost, level: LevelRef, player: mod_api::EntityRef) {
    if let Some(at) = player.position(&*host) {
        deny_at(host, level, at);
    }
}

/// `AllSoundEvents.DENY.playOnServer(level, player.blockPosition())`: a filter slot refused.
pub fn deny_at(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    let pos = at.map(|v| v.floor() as i32);
    super::play_at_block(host, level, sounds::DENY, pos, 1.0, 1.0);
}

// ---- Thrown eggs and sand paper ----

/// `BlazeBurnerHandler.thrownEggsGetEatenByBurner`: an egg thrown at a blaze burner is eaten
/// instead of breaking: the egg is gone, a burner not on special fuel burns 80 ticks longer on
/// normal fuel, and the blaze munches. True when it was eaten (the impact is cancelled).
pub fn egg_impact(host: &mut dyn ServerHost, event: &mod_api::ProjectileImpactEvent<'_>) -> bool {
    use crate::processing::burner::{BURN_TIME, FUEL_LEVEL, Fuel, HeatLevel, heat_level};
    if event.kind != "minecraft:egg" || event.entity.is_some() {
        return false;
    }
    let Some(level) = host.level(event.dimension) else { return false };
    // `BlockPos.containing(hitResult.getLocation())`.
    let pos = event.at.map(|v| v.floor() as i32);
    if level.block(&*host, pos).is_none_or(|b| b.id(&*host) != "create:blaze_burner") {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let lo = event.at.map(|v| v - 1.0);
    let hi = event.at.map(|v| v + 1.0);
    if let Some(egg) = level.entities_in(&*host, lo, hi).unwrap_or_default().into_iter().find(|e| e.id() == event.projectile) {
        let _ = egg.discard(host);
    }
    let data = entity.data(&*host).unwrap_or_default();
    let fuel = crate::kinetics::world::get_i32(&data, FUEL_LEVEL);
    if fuel != Fuel::Special as i32 {
        let burn = (crate::kinetics::world::get_i32(&data, BURN_TIME) + 80).clamp(0, 10_000);
        let mut out = mod_api::Compound::new();
        out.insert(FUEL_LEVEL.into(), mod_api::Tag::Int(Fuel::Normal as i32));
        out.insert(BURN_TIME.into(), mod_api::Tag::Int(burn));
        let _ = entity.merge_data(host, out);
        // `updateBlockState`.
        let heat: HeatLevel = heat_level(Fuel::Normal, burn);
        if level.block_property(&*host, pos, "blaze").as_deref() != Some(heat.name()) {
            crate::features::shared().kinetics.set_property_later(level.dimension_id(), pos, "blaze", heat.name());
        }
        crate::features::shared().kinetics.sync(level.dimension_id(), pos);
    }
    super::play_at_block(host, level, sounds::BLAZE_MUNCH, pos, 1.0, 1.0);
    true
}

/// `SandPaperItem.triggerUseEffects`, each tick of a player's polish (`remaining` ticks left of
/// 32): a crumb of the item being polished at the mouth (`spawnItemParticles`), and every 7 ticks
/// from the 6th the sanding sound (`getEatingSound`, played by the player for everyone).
pub fn sanding_tick(host: mod_api::HostSide<'_>, entity: Option<i32>, remaining: i32) {
    let mod_api::HostSide::Server(host) = host else { return };
    if entity.is_some() {
        return;
    }
    let Some(player) = host.players().acting_player() else { return };
    let Some(polishing) = crate::processing::sandpaper::polishing(player.uuid()) else { return };
    let Some(level) = player.level(&*host) else { return };
    let e = player.entity();
    let (Some(at), Some([yaw, pitch])) = (e.position(&*host), e.rotation(&*host)) else { return };
    let ticks_using = 32 - remaining;
    if (ticks_using - 6) % 7 == 0 {
        let volume = 0.9 + 0.2 * rand::f32();
        let pitch = rand::f32() * 0.2 + 0.9;
        if level.play_sound(host, "create:sanding_short", at, SoundSource::Players, volume, pitch) {
            probe::server_sound("create:sanding_short");
        }
    }
    // `LivingEntity.spawnItemParticles(stack, 1)`: turned by the look, from the eyes.
    let turn = |v: [f64; 3]| {
        let (sx, cx) = f64::from(-pitch).to_radians().sin_cos();
        let v = [v[0], v[1] * cx + v[2] * sx, v[2] * cx - v[1] * sx];
        let (sy, cy) = f64::from(-yaw).to_radians().sin_cos();
        [v[0] * cy + v[2] * sy, v[1], v[2] * cy - v[0] * sy]
    };
    let m = turn([(f64::from(rand::f32()) - 0.5) * 0.1, rand::f64() * 0.1 + 0.1, 0.0]);
    let o = turn([(f64::from(rand::f32()) - 0.5) * 0.3, -f64::from(rand::f32()) * 0.6 - 0.3, 0.6]);
    if let Some(p) = item(&polishing) {
        send(host, level, &p, [at[0] + o[0], at[1] + 1.62 + o[1], at[2] + o[2]], [m[0], m[1] + 0.05, m[2]]);
    }
}

/// `SandPaperItem.spawnParticles` from a deployer's `Particle` (`spawnedItemEffects`): twenty
/// crumbs of `stack` at `at`, each moving `offsetRandomly(0, 0.125)`.
pub fn sand_crumbs(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], stack: &ItemStack) {
    let Some(p) = item(stack) else { return };
    for _ in 0..20 {
        let v = rand::offset([0.0; 3], 0.125);
        send(host, level, &p, at, v);
    }
}
