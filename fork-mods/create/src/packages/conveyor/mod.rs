//! The chain conveyor and the frogport (package L2 of the Create-95 plan).
//!
//! - [`chain`]: the conveyor's saved data, chain geometry and routing table.
//! - [`conveyor`]: the conveyor's server tick, its chains and packages.
//! - [`port`]: the frogport's block entity, inventory and target.
//! - [`select`]: the client's chain picking, chain laying and the packets.
//! - [`render`]: the conveyor's and the frogport's drawing.
//! - [`screen`]: the frogport's screen.
//! - [`ride`]: riding the chains with a wrench.
//!
//! Also the funnel swap L1 needed: a funnel placed facing sideways over a belt or a depot
//! becomes the belt funnel right after it is placed ([`funnel_place`]), since the placement
//! hook can't answer with another block.

pub mod chain;
pub mod conveyor;
pub mod port;
pub mod render;
pub mod ride;
pub mod screen;
pub mod select;

use std::sync::Mutex;

use mod_api::{BlockUpdateFlags, ClientHost, Flow, HostSide, LevelRef, Registrar, RegistrationContext, ServerHost};

use crate::features::{Feature, KineticBlock, Part};
use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::kinds::{Desc, Look, both};

pub struct Conveyors;

pub static FEATURE: Conveyors = Conveyors;

/// Funnels placed this tick, swapped to belt funnels after the level's tick.
static FUNNELS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Frogports placed this tick and their placement data (`setPlacedBy`), written at the level
/// tick: the block entity doesn't exist yet while the place hook runs.
static PORTS_PLACED: Mutex<Vec<(String, [i32; 3], mod_api::Compound)>> = Mutex::new(Vec::new());

const SYNC: &[&str] = &[chain::CONNECTIONS, chain::LOOPING, chain::TRAVELLING, chain::REVERSED, chain::SENT, chain::DESTROY_EFFECT];

/// `ChainConveyorBlock`: a vertical shaft through it, `setImpact(1.0)`; its chains turn the
/// conveyors they reach.
fn describe(_prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    Some(Desc { impact: 1.0, look: Look::None, links: true, ..Desc::new(Axis::Y, both(Axis::Y)) })
}

fn draw(host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    render::draw_conveyor(host, event);
}

static KINETIC: &[KineticBlock] = &[KineticBlock {
    path: conveyor::PATH,
    describe,
    ticks: true,
    tick: Some(conveyor::tick),
    sync: SYNC,
    draw: Some(draw),
}];

/// The kinetic block entity's `pre_remove_side_effects` for a chain conveyor: its chains and
/// packages (called from `lib.rs`).
pub fn removal_drops(block: Option<&str>, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
    if block != Some(conveyor::ID) {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    event.drops.extend(conveyor::removal_drops(pos, &event.entity.nbt));
}

/// How far a chain conveyor draws (its chains), for `block_entity_render_bounding_box`
/// (called from `lib.rs`).
pub fn render_bounds(event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>) {
    if !event.entity.nbt.contains_key(&chain::CONNECTIONS.into()) {
        return;
    }
    let reach = render::reach(&event.entity.nbt);
    for i in 0..3 {
        event.bounds[i] = event.bounds[i].min(-reach);
        event.bounds[i + 3] = event.bounds[i + 3].max(1.0 + reach);
    }
}

/// `FunnelItem.getPlacementState`'s belt funnel: a funnel facing sideways over a belt that
/// carries items, or over a depot.
fn funnel_place(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host)) else { return };
    let belt_name = match id.as_str() {
        "create:andesite_funnel" => "create:andesite_belt_funnel",
        "create:brass_funnel" => "create:brass_belt_funnel",
        _ => return,
    };
    let Some(facing) = level.block_property(&*host, pos, "facing").and_then(|f| Dir::parse(&f)) else { return };
    if facing.axis() == Axis::Y {
        return;
    }
    let extracting = level.block_property(&*host, pos, "extracting").as_deref() == Some("true");
    let below = [pos[0], pos[1] - 1, pos[2]];
    let Some(below_id) = level.block(&*host, below).map(|b| b.id(&*host)) else { return };
    let below_facing = match below_id.as_str() {
        "create:belt" => {
            let slope = level.block_property(&*host, below, "slope").unwrap_or_else(|| "horizontal".into());
            if !crate::logistics::belt::Slope::parse(&slope).carries() {
                return;
            }
            let Some(f) = level.block_property(&*host, below, "facing").and_then(|f| Dir::parse(&f)) else { return };
            Some(f)
        }
        // `DirectBeltInputBehaviour.allowingBeltFunnels`: depots, ejectors (a `DepotBehaviour`) and drains.
        "create:depot" | "create:weighted_ejector" | "create:item_drain" => None,
        _ => return,
    };
    let shape = crate::logistics::funnel::belt_funnel_shape(below_facing, facing, extracting);
    let water = level.block_property(&*host, pos, "waterlogged").unwrap_or_else(|| "false".into());
    let text = format!("{belt_name}[facing={},powered=false,shape={shape},waterlogged={water}]", facing.name());
    let Some(state) = host.block_state_id(&text) else { return };
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
}

impl Feature for Conveyors {
    fn name(&self) -> &'static str {
        "packages::conveyor"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let ports = registrar.block_entity_type("package_frogport").blocks(&["package_frogport"]).build();
        let attached = registrar.block_entity_part(&ports, port::PortEntity);
        debug_assert!(attached.is_ok(), "the frogport part attaches once: {attached:?}");
        registrar.menu_part(port::MENU, port::PortMenu);
        let block = registrar.block_key(port::BLOCK);
        let all: Vec<usize> = (0..port::SLOTS).collect();
        registrar.block_container(
            &block,
            mod_api::ModContainer {
                slots: port::SLOTS,
                faces: std::array::from_fn(|_| all.clone()),
                inputs: all.clone(),
                outputs: all,
                menu: Some(port::MENU.into()),
            },
        );
        registrar.block_capability_before_game(&mod_api::ITEMS, &block, |_, at, _, _| {
            Some(Box::new(port::PortItems { level: at.level, pos: at.pos }) as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
        });
        let _ = conveyor::CHAIN_KEY.set(registrar.item_key(conveyor::CHAIN_ITEM));
        select::register(registrar);
        ride::register(registrar);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let dim = level.dimension_id().to_owned();
        let mine: Vec<[i32; 3]> = {
            let mut q = FUNNELS.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _)| *d == dim);
            *q = rest;
            mine.into_iter().map(|(_, p)| p).collect()
        };
        for pos in mine {
            funnel_place(host, level, pos);
        }
        let ports: Vec<_> = {
            let mut q = PORTS_PLACED.lock().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, ..)| *d == dim);
            *q = rest;
            mine
        };
        for (_, pos, write) in ports {
            port::apply_placed(host, level, pos, write);
        }
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        let placed = host.block_state_string(event.state).unwrap_or_default();
        let id = placed.split('[').next().unwrap_or_default();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        match id {
            "create:andesite_funnel" | "create:brass_funnel" => {
                FUNNELS.lock().unwrap().push((host.dimension().to_owned(), pos));
            }
            port::BLOCK => {
                if let Some(player) = event.placer.and(host.players().acting_player())
                    && let Some(level) = host.level(host.dimension())
                {
                    let pending = select::take_pending(player);
                    let write = port::placed(&*host, level, pos, player, pending);
                    PORTS_PLACED.lock().unwrap().push((host.dimension().to_owned(), pos, write));
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    /// A player breaking a conveyor: its chains drop along them, none in creative (`destroy`).
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else { return Flow::Continue };
        if !conveyor::is_conveyor(&*host, level, pos) {
            return Flow::Continue;
        }
        let creative = host.players().acting_player().is_some_and(|p| p.is_creative(&*host).unwrap_or(false));
        conveyor::broken_by_player(host, level, pos, creative);
        Flow::Continue
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        select::use_item_on_block(host, event)
    }

    fn interaction_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
        select::interaction_key(host, event)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        select::client_tick(host);
        ride::client_tick(host);
        screen::client_tick(host);
    }

    fn world_draw(&self, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        select::world_draw(host, event);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screen::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        screen::mouse_pressed(host, event)
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        screen::key_pressed(host, event)
    }

    fn screen_char_typed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        screen::char_typed(host, event)
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        KINETIC
    }

    fn parts(&self) -> &'static [Part] {
        render::PARTS
    }
}
