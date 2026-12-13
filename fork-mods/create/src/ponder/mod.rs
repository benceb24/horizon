//! Ponder (`net.createmod.ponder`, MIT) and Create's scenes: hold W over an item with scenes
//! and its animated explanations open in a screen of their own.
//!
//! - `scene`: the runtime (`PonderScene`, instructions, elements, `seekToTime`).
//! - `builder`: the scene DSL, one method per `SceneBuilder` / `CreateSceneBuilder` call.
//! - `selection`: `Selection` and `SceneBuildingUtil` (`util.at`, `util.from_to`, ...).
//! - `level`, `sim`: the scene's blocks, belts, items, particles.
//! - `draw`, `ui`, `index`, `tooltip`: drawing, `PonderUI`, the tag screens, the tooltip.
//! - `registry`, `tags`, `scenes/*`: which items open which scenes, one file per group.
//!
//! How to add a scene group: `status/p3.md`.

pub mod builder;
pub mod draw;
pub mod index;
pub mod level;
pub mod registry;
pub mod scene;
pub mod scenes;
pub mod selection;
pub mod sim;
pub mod tags;
pub mod tooltip;
pub mod ui;

/// What a scene file needs: `use crate::ponder::prelude::*;`.
pub mod prelude {
    pub use super::builder::{Aabb, IntoSlot, EmitKind, Emitter, Item, PressMode, SceneBuilder, StateExt, item, items, new_slot, put_bool, put_float, put_int, put_string};
    pub use super::registry::Registry;
    pub use super::scene::{Link, Palette, Pointing, Slot};
    pub use super::selection::{Dir, Pos, Selection, Util, V3, above, below, east, north, offset, south, vadd, vscale, vsub, west};
    pub use super::sim::ParrotPose;
    pub use super::tags::*;
    pub use crate::schematics::core::template::State;
}

use std::cell::RefCell;

use mod_api::{ClientHost, Flow};

use index::{Click, TagScreen, Target};
use ui::{Action, PonderUi};

enum Screen {
    Ponder(Box<PonderUi>),
    /// A tag's screen, over the scenes it was opened from.
    Tag(TagScreen, Option<Box<PonderUi>>),
}

#[derive(Default)]
struct State {
    screen: Option<Screen>,
    /// An item whose scenes open next tick, and the tries left.
    pending: Option<(String, Option<mod_api::ItemStack>, u8)>,
    /// The player inventory was open when the scenes opened: back to it on close.
    back_to_inventory: bool,
    close: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// The GUI size at the last draw, for the mouse hooks (their events carry no size).
    static SIZE: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([480.0, 270.0]) };
}

/// The item the open scenes are about (`PonderUI.getSubject`).
pub fn open_subject() -> Option<String> {
    STATE.with(|s| match &s.borrow().screen {
        Some(Screen::Ponder(ui)) => Some(ui.item.clone()),
        _ => None,
    })
}

/// Opens `item`'s scenes next tick (`ScreenOpener.transitionTo(PonderUI.of(stack))`).
pub fn request_open(item: &str) {
    STATE.with(|s| s.borrow_mut().pending = Some((registry::full_id(item), None, 10)));
}

pub fn is_open() -> bool {
    STATE.with(|s| s.borrow().screen.is_some())
}

pub struct Ponder;

pub static FEATURE: Ponder = Ponder;

fn ours(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some("create") && is_open()
}

fn client_tick(host: &mut dyn ClientHost) {
    tooltip::client_tick(&*host);
    if let Some((item, stack)) = tooltip::HOLD.with(|h| h.borrow_mut().open.take()) {
        let inventory = host.current_screen().is_some_and(|s| s.id == "inventory" && s.menu.is_none());
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.pending = Some((item, Some(stack), 10));
            s.back_to_inventory = inventory;
        });
    }
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        if let Some((item, stack, tries)) = s.pending.take() {
            if host.mod_screen() != Some("create") && host.current_screen().is_some() {
                host.close_screen();
            }
            let opened = host.mod_screen() == Some("create") || host.mod_screen_open("create");
            if opened {
                if let Some(ui) = PonderUi::of(&*host, &item, stack, 0) {
                    s.screen = Some(Screen::Ponder(Box::new(ui)));
                } else {
                    host.mod_screen_close("create");
                }
            } else if tries > 0 {
                s.pending = Some((item, stack, tries - 1));
            }
            return;
        }
        if s.screen.is_none() {
            return;
        }
        let gone = host.mod_screen() != Some("create");
        if s.close || gone {
            s.close = false;
            s.screen = None;
            if !gone {
                host.mod_screen_close("create");
            }
            if std::mem::take(&mut s.back_to_inventory) {
                host.open_inventory();
            }
            return;
        }
        match s.screen.as_mut() {
            Some(Screen::Ponder(ui)) => ui.tick(&*host),
            Some(Screen::Tag(..)) | None => {}
        }
    });
}

fn act(host: &dyn ClientHost, s: &mut State, action: Option<Action>) {
    match action {
        Some(Action::Close) => s.close = true,
        Some(Action::OpenTag(id)) => {
            if let Some(tag) = tags::get(id) {
                let prev = match s.screen.take() {
                    Some(Screen::Ponder(ui)) => Some(ui),
                    _ => None,
                };
                s.screen = Some(Screen::Tag(TagScreen { target: Target::Tag(tag) }, prev));
            }
        }
        None => {}
    }
    let _ = host;
}

fn click_tag(host: &dyn ClientHost, s: &mut State, click: Click) {
    match click {
        Click::Back => {
            s.screen = match s.screen.take() {
                Some(Screen::Tag(_, Some(prev))) => Some(Screen::Ponder(prev)),
                _ => {
                    s.close = true;
                    None
                }
            };
        }
        Click::Item(item) => {
            if let Some(ui) = PonderUi::of(host, &item, None, 0) {
                s.screen = Some(Screen::Ponder(Box::new(ui)));
            }
        }
        Click::Tag(id) => {
            if let Some(tag) = tags::get(id) {
                let prev = match s.screen.take() {
                    Some(Screen::Tag(_, p)) => p,
                    Some(Screen::Ponder(p)) => Some(p),
                    None => None,
                };
                s.screen = Some(Screen::Tag(TagScreen { target: Target::Tag(tag) }, prev));
            }
        }
    }
}

impl crate::features::Feature for Ponder {
    fn name(&self) -> &'static str {
        "ponder"
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        client_tick(host);
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        tooltip::item_tooltip(host, event.stack, event.lines);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        if !ours(host) {
            return;
        }
        let m = event.screen.mouse;
        let partial = event.screen.partial_tick;
        SIZE.with(|s| s.set(event.draw.size()));
        STATE.with(|s| match s.borrow_mut().screen.as_mut() {
            Some(Screen::Ponder(ui)) => ui.render(host, &mut *event.draw, m, partial),
            Some(Screen::Tag(t, _)) => t.render(host, &mut *event.draw, m),
            None => {}
        });
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        let m = event.screen.mouse;
        let size = SIZE.with(|s| s.get());
        STATE.with(|cell| {
            let mut s = cell.borrow_mut();
            match s.screen.as_mut() {
                Some(Screen::Ponder(ui)) => {
                    let a = ui.mouse_pressed(host, size, m, event.button);
                    act(host, &mut s, a);
                }
                Some(Screen::Tag(t, _)) => {
                    if event.button == 0
                        && let Some(c) = t.click(size, m)
                    {
                        click_tag(host, &mut s, c);
                    }
                }
                None => {}
            }
        });
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_mouse_released(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        STATE.with(|s| {
            if let Some(Screen::Ponder(ui)) = s.borrow_mut().screen.as_mut() {
                ui.mouse_released();
            }
        });
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_mouse_scrolled(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        let forward = event.scroll[1] > 0.0;
        STATE.with(|s| {
            if let Some(Screen::Ponder(ui)) = s.borrow_mut().screen.as_mut() {
                ui.scroll(host, forward);
            }
        });
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_mouse_dragged(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        let delta = event.delta;
        STATE.with(|s| {
            if let Some(Screen::Ponder(ui)) = s.borrow_mut().screen.as_mut() {
                ui.mouse_dragged(delta);
            }
        });
        event.cancelled = true;
        Flow::Cancel
    }

    fn screen_key_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        let key = event.key.to_string();
        let key = key.as_str();
        STATE.with(|cell| {
            let mut s = cell.borrow_mut();
            match s.screen.as_mut() {
                Some(Screen::Ponder(ui)) => {
                    let a = ui.key(host, key);
                    act(host, &mut s, a);
                }
                Some(Screen::Tag(..)) => {
                    if matches!(key, "key.keyboard.e" | "key.keyboard.escape") {
                        click_tag(host, &mut s, Click::Back);
                    }
                }
                None => {}
            }
        });
        event.cancelled = true;
        Flow::Cancel
    }
}
