//! Kinetics and power gaps: sequenced gearshift, flywheel, steam whistle, valve, crusher and
//! placement fixes. Package K1 of the Create-95 plan.

use mod_api::{ClientHost, Flow, HostSide, Registrar, RegistrationContext};

use crate::features::{Feature, KineticBlock};

pub mod flywheel;
pub mod sequencer;
pub mod sequencer_screen;
pub mod whistle;

pub struct K1;

pub static FEATURE: K1 = K1;

static KINETIC: &[KineticBlock] = &[
    KineticBlock {
        path: "sequenced_gearshift",
        describe: sequencer::describe,
        ticks: true,
        tick: Some(sequencer::tick),
        sync: &[sequencer::INSTRUCTIONS, sequencer::INDEX],
        draw: Some(sequencer::draw),
    },
    KineticBlock { draw: Some(flywheel::draw), ..KineticBlock::new("flywheel", flywheel::describe) },
    KineticBlock {
        path: "steam_whistle",
        describe: whistle::describe,
        ticks: true,
        tick: Some(whistle::tick),
        sync: &[whistle::PITCH, whistle::LIT],
        draw: Some(whistle::draw),
    },
];

impl Feature for K1 {
    fn name(&self) -> &'static str {
        "kinetics::more"
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        sequencer_screen::register(registrar);
        let _ = crate::placement::VERTICAL_GEARBOX.set(registrar.item_key("create:vertical_gearbox"));
    }

    fn kinetic(&self) -> &'static [KineticBlock] {
        KINETIC
    }

    /// `PumpBlock.getRotatedBlockState`: a wrench turns a pump round, whatever face it hits.
    fn wrench(&self, host: &mut dyn mod_api::ServerHost, click: &mod_api::BlockClick<'_>) -> Option<mod_api::InteractionResult> {
        let player = host.players().acting_player()?;
        let level = player.level(&*host)?;
        let state = level.block_state(&*host, click.pos)?;
        let full = host.block_state_string(state)?;
        if !full.starts_with("create:mechanical_pump[") {
            return None;
        }
        let facing = level.block_property(&*host, click.pos, "facing")?;
        let turned = crate::kinetics::geometry::Dir::parse(&facing)?.opposite();
        let text = full.replace(&format!("facing={facing}"), &format!("facing={}", turned.name()));
        let new = host.block_state_id(&text)?;
        let _ = level.set_block(host, click.pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
        crate::fx::machines::wrench_rotate(host, level, click.pos);
        Some(mod_api::InteractionResult::Success)
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let mut host = host;
        if whistle::use_item_on_block(host.reborrow(), event) == Flow::Cancel {
            return Flow::Cancel;
        }
        sequencer_screen::use_item_on_block(host, event)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        sequencer_screen::client_tick(host);
        whistle::client_tick(host);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        sequencer_screen::render(host, event);
    }

    fn screen_mouse_pressed(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some("create")
            && sequencer_screen::is_open()
            && sequencer_screen::clicked(event.button as i32, event.screen.mouse)
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some("create")
            && sequencer_screen::is_open()
            && sequencer_screen::scrolled(host, event.screen.mouse, event.scroll[1] as f32, host.modifiers().shift())
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
