//! The portable fluid interface (`PortableFluidInterfaceBlockEntity`, the fluid half of
//! `PortableStorageInterfaceMovement`).
//!
//! It meets and holds a contraption as the item interface does (`psi::visit_block`,
//! `psi::tick_actor_block`: a moving fluid interface connects only to a standing fluid interface).
//! While connected the standing one's fluid handler is the contraption's tanks
//! (`MountedStorageManager.getFluids`): each fluid tank structure it carries (its controller, a
//! tank of `width² × height` buckets) and each creative tank, in the order the structure keeps its
//! blocks. A fill works while connected, a drain only then too (`canTransfer`); either keeps the
//! connection up (`onContentTransferred`). Not connected, it is an empty handler.

use mod_api::{
    BlockEntityPart, BlockPart, ClientHost, Compound, FluidResource, FluidStack, Host, MovingStructureId,
    Registrar, RegistrationContext, ResourceHandler, ServerHost, Tag, Transaction,
};

use crate::contraptions::psi;
use crate::features::{Actor, ActorTick};
use crate::fluids::tank;
use crate::kinetics::geometry::Dir;
use crate::kinetics::world::get_i32;
use crate::redstone::link::slots;

pub const ID: &str = "create:portable_fluid_interface";

pub const ACTOR: Actor = Actor {
    block: ID,
    name: "portable_fluid_interface",
    reach: 1.85,
    tick: actor_tick,
    draw: Some(draw_carried),
};

pub const PARTS: [crate::features::Part; 3] = [
    ("pfi_middle", "create:block/portable_fluid_interface/block_middle", Dir::Up),
    ("pfi_middle_powered", "create:block/portable_fluid_interface/block_middle_powered", Dir::Up),
    ("pfi_top", "create:block/portable_fluid_interface/block_top", Dir::Up),
];

fn actor_tick(host: &mut dyn ServerHost, t: &mut ActorTick<'_>) {
    let rotation = t.info.pose.rotation;
    if t.visit {
        psi::visit_block(host, ID, t.level, t.structure, t.facing, rotation, t.world, t.grid, t.data);
        t.first = false;
    }
    t.stall = psi::tick_actor_block(host, ID, t.level, t.structure, t.facing, rotation, t.world, t.motion, t.data, t.stall);
}

// --- The block in the world. ---

struct InterfaceEntity;

pub fn register(registrar: &mut dyn Registrar, _context: &RegistrationContext) {
    let ty = registrar
        .block_entity_type("portable_fluid_interface")
        .blocks(&["portable_fluid_interface"])
        .build();
    let attached = registrar.block_entity_part(&ty, InterfaceEntity);
    debug_assert!(attached.is_ok(), "portable_fluid_interface: {attached:?}");
    let key = registrar.block_key(ID);
    registrar.block_capability(&mod_api::FLUIDS, &key, |host, at, _, _| {
        Some(Box::new(handler(&*host, at.level, at.pos)) as Box<dyn ResourceHandler<FluidResource>>)
    });
}

#[mod_api::horizon_part]
impl BlockPart for InterfaceEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for InterfaceEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut mod_api::BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if crate::contraptions::carried_by(&event.entity.nbt).is_some() {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        }
        let (changed, sync) = psi::tick(&*host, level, event.pos, &mut event.entity.nbt);
        if sync {
            crate::features::shared().kinetics.sync(level.dimension_id(), event.pos);
        }
        if !changed {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for k in [psi::TIMER, psi::DISTANCE, psi::POWERED] {
            if let Some(v) = event.entity.nbt.get(&k.into()) {
                tag.insert(k.into(), v.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let facing = crate::redstone::state::prop(host, event.state, "facing")
            .and_then(|f| Dir::parse(&f))
            .unwrap_or(Dir::Up);
        crate::render_logistics::front_light(host, event.pos, facing, &mut *event.draw);
        if let Some(sid) = crate::contraptions::carried_by(&event.entity.nbt) {
            crate::render::draw_carried_actor(
                host,
                &crate::features::shared().models,
                event.pos,
                sid,
                crate::contraptions::actors::Kind::of(ID).unwrap_or(crate::contraptions::actors::Kind::Psi),
                facing,
                &mut *event.draw,
            );
            return;
        }
        let nbt = &event.entity.nbt;
        let lit = psi::connected(get_i32(nbt, psi::TIMER));
        draw_parts(&mut *event.draw, facing, lit, psi::extension(nbt));
    }
}

// --- The contraption's tanks. ---

/// One tank the contraption carries: where, how much it holds at most, creative or not.
struct Carried {
    local: [i32; 3],
    capacity: u32,
    creative: bool,
}

/// `MountedStorageManager.getFluids`: the carried tank controllers and creative tanks, in order.
fn carried_tanks(host: &dyn ServerHost, info: &mod_api::MovingStructureInfo) -> Vec<(Carried, Option<FluidStack>)> {
    let Some(blocks) = host.structure_blocks(info.id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for b in blocks {
        let Some(name) = host.block_state_string(b.state) else {
            continue;
        };
        let id = name.split('[').next().unwrap_or("");
        if !tank::is_tank(id) {
            continue;
        }
        let Some(nbt) = &b.nbt else {
            continue;
        };
        // Its controller as it was when the structure was put together.
        let world = [0, 1, 2].map(|i| info.origin[i] + b.pos[i]);
        let part = tank::read_part(host, world, nbt);
        if !part.is_controller() {
            continue;
        }
        out.push((
            Carried {
                local: b.pos,
                capacity: tank::capacity(part.width, part.height),
                creative: id == "create:creative_fluid_tank",
            },
            part.fluid,
        ));
    }
    out
}

fn write(host: &mut dyn ServerHost, sid: MovingStructureId, local: [i32; 3], fluid: Option<FluidStack>) -> bool {
    let Some(mut nbt) = host
        .structure_blocks(sid)
        .and_then(|bs| bs.into_iter().find(|b| b.pos == local))
        .and_then(|b| b.nbt)
    else {
        return false;
    };
    let tag = crate::fluids::tanks::tag(&*host, &[fluid]);
    nbt.insert(tank::FLUIDS.into(), tag);
    host.set_structure_block_entity(sid, local, Some(nbt)).is_ok()
}

/// The standing interface's fluid handler (`InterfaceFluidHandler`).
pub struct InterfaceFluids {
    level: mod_api::LevelRef,
    pos: [i32; 3],
    /// The connected contraption.
    sid: Option<MovingStructureId>,
}

pub fn handler(host: &dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) -> InterfaceFluids {
    let sid = host
        .block_entity(level, pos)
        .and_then(|e| e.data(host))
        .filter(|n| psi::connected(get_i32(n, psi::TIMER)))
        .and_then(|n| psi::link(&n));
    InterfaceFluids { level, pos, sid }
}

impl InterfaceFluids {
    fn tanks(&self, host: &dyn ServerHost) -> Vec<(Carried, Option<FluidStack>)> {
        let Some(sid) = self.sid else {
            return Vec::new();
        };
        let Some(info) = host.structure_info(sid) else {
            return Vec::new();
        };
        carried_tanks(host, &info)
    }

    /// `onContentTransferred`.
    fn transferred(&self, host: &mut dyn ServerHost) {
        if let Some(e) = host.block_entity(self.level, self.pos) {
            let mut w = Compound::new();
            w.insert(psi::TIMER.into(), Tag::Int(psi::TIMEOUT + psi::ANIMATION));
            let _ = e.merge_data(host, w);
            psi::changed(self.level, self.pos);
        }
    }
}

impl ResourceHandler<FluidResource> for InterfaceFluids {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.tanks(&*host).len()
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.tanks(&*host)
            .into_iter()
            .nth(index)
            .and_then(|(_, f)| f)
            .filter(|f| f.amount > 0)
            .map(|f| FluidResource::of(&f))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.tanks(&*host).into_iter().nth(index).and_then(|(_, f)| f).map_or(0, |f| f.amount)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, _resource: &FluidResource) -> u32 {
        self.tanks(&*host).into_iter().nth(index).map_or(0, |(c, _)| c.capacity)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        let Some(sid) = self.sid else {
            return 0;
        };
        let Some((c, held)) = self.tanks(&*host).into_iter().nth(index) else {
            return 0;
        };
        let held = held.filter(|f| f.amount > 0);
        let went = match &held {
            None => amount.min(c.capacity),
            Some(s) if resource.matches(s) => amount.min(c.capacity.saturating_sub(s.amount)),
            Some(_) => 0,
        };
        if c.creative {
            // `CreativeSmartFluidTank.fill`: voided; an empty one takes the fluid's kind.
            if held.is_none() {
                write(host, sid, c.local, Some(resource.to_stack(c.capacity)));
            }
            self.transferred(host);
            return amount;
        }
        if went == 0 {
            return 0;
        }
        let new = held.as_ref().map_or(0, |s| s.amount) + went;
        if !write(host, sid, c.local, Some(resource.to_stack(new))) {
            return 0;
        }
        self.transferred(host);
        went
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        let Some(sid) = self.sid else {
            return 0;
        };
        let Some((c, Some(held))) = self.tanks(&*host).into_iter().nth(index) else {
            return 0;
        };
        if held.amount == 0 || !resource.matches(&held) {
            return 0;
        }
        let took = amount.min(held.amount);
        if took == 0 {
            return 0;
        }
        if !c.creative {
            let rest = held.amount - took;
            let fluid = (rest > 0).then(|| resource.to_stack(rest));
            if !write(host, sid, c.local, fluid) {
                return 0;
            }
        }
        self.transferred(host);
        took
    }
}

// --- Drawing. ---

/// `PortableStorageInterfaceRenderer` with the fluid interface's parts: the middle (lit while
/// connected) and the top, pushed out by `progress`.
fn draw_parts(draw: &mut dyn mod_api::BlockEntityDrawContext, facing: Dir, lit: bool, progress: f32) {
    let models = &crate::features::shared().models;
    let middle = if lit { "pfi_middle_powered" } else { "pfi_middle" };
    let c = [0.5, 0.5, 0.5];
    for (part, out) in [(middle, progress * 0.5 + 0.375), ("pfi_top", progress)] {
        let Some(model) = models.get(part, Dir::Up) else {
            continue;
        };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], slots::horizontal_angle(facing), c);
        let x = match facing {
            Dir::Up => 0.0,
            Dir::Down => 180.0,
            _ => 90.0,
        };
        draw.rotate_about([1.0, 0.0, 0.0], x, c);
        draw.translate([0.0, out, 0.0]);
        let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
}

fn draw_carried(_host: &dyn ClientHost, d: &mut crate::features::ActorDraw<'_>) {
    draw_parts(&mut *d.draw, d.facing, false, 0.0);
}
