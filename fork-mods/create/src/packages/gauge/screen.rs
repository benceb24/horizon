//! The gauge's screens and packets.
//!
//! - `FactoryPanelScreen`: the inputs (amounts on the wheel, a click disconnects one), the
//!   output and its count, the address, promises (a click clears them) and how long they last,
//!   the crafting toggle when a crafting recipe fits the inputs, "new input" and "relocate"
//!   (which start the connection mode, [`super::connect`]), reset and confirm. Closing sends it
//!   all (`FactoryPanelConfigurationPacket`).
//! - `FactoryPanelSetItemScreen` (a ghost-item menu in Create): the item a new panel watches.
//!   The port draws it as the mod's own screen: a click on one of your items picks it.
//!
//! The server opens both (`create:gauge_open`). Clients may lack the recipe book, so the server
//! looks for the crafting recipe (`searchForCraftingRecipe`) and sends it with the opening.

use std::sync::{Mutex, OnceLock};

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::serde_json::Value;
use mod_api::{ClientHost, Compound, Flow, Host, ItemStack, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, Text, ToClient, ToServer, VarInt};

use super::behaviour;
use super::panel::{self, PanelPos, Panels};
use crate::processing::items::{self, HostTags};
use crate::processing::recipes::{self, Ingredient};
use crate::ui::{self, icons, textures};

#[derive(Debug, Clone, PayloadCodec)]
pub struct Open {
    pub at: String,
    /// 0: the gauge's screen, 1: the "item to monitor" screen.
    pub kind: VarInt,
    /// The crafting recipe that fits: its result count and the nine cells (item ids), or empty.
    pub recipe: String,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub at: String,
    pub address: String,
    /// `x y z slot=amount` joined by `,`.
    pub inputs: String,
    /// Nine item ids (empty for none) joined by `;`, or empty when crafting is off.
    pub craft: String,
    pub output: VarInt,
    pub promise_interval: VarInt,
    pub remove: String,
    pub clear_promises: bool,
    pub reset: bool,
    pub redstone_reset: bool,
}

#[derive(Debug, Clone, PayloadCodec)]
pub struct SetItem {
    pub at: String,
    pub item: String,
}

/// `FactoryPanelConnectionPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Connect {
    pub from: String,
    pub to: String,
    pub relocate: bool,
}

/// `FactoryPanelEffectPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Effect {
    pub from: String,
    pub to: String,
    pub success: bool,
}

static OPEN: OnceLock<ToClient<Open>> = OnceLock::new();
static EFFECT: OnceLock<ToClient<Effect>> = OnceLock::new();
static CONFIGURE: OnceLock<ToServer<Configure>> = OnceLock::new();
static SET_ITEM: OnceLock<ToServer<SetItem>> = OnceLock::new();
static CONNECT: OnceLock<ToServer<Connect>> = OnceLock::new();

/// `BlockEntityConfigurationPacket`: within `range` blocks of the player.
fn in_range(host: &dyn Host, player: PlayerRef, pos: [i32; 3], range: f64) -> bool {
    let Some(at) = player.entity().position(host) else { return false };
    (0..3).map(|i| (at[i] - (f64::from(pos[i]) + 0.5)).powi(2)).sum::<f64>() <= range * range
}

fn send_effect(host: &mut dyn ServerHost, player: PlayerRef, from: PanelPos, to: PanelPos, success: bool) {
    if let Some(t) = EFFECT.get() {
        let _ = t.send(host, player, &Effect { from: from.encode(), to: to.encode(), success });
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    behaviour::set_effect_sink(send_effect);
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Configure>(PayloadId("create:gauge_configure".into()), |c, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive_configure(host, player, &c);
        Ok(())
    });
    let _ = CONFIGURE.set(token);
    let token = view.play_to_server_typed::<SetItem>(PayloadId("create:gauge_set_item".into()), |c, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let Some(at) = PanelPos::decode(&c.at) else { return Ok(()) };
        let Some(level) = player.level(&*host) else { return Ok(()) };
        if in_range(&*host, player, at.pos, 20.0) {
            let stack = (!c.item.is_empty()).then(|| items::stack_of(&*host, &c.item, 1)).flatten();
            behaviour::set_filter(host, level, at, stack);
        }
        Ok(())
    });
    let _ = SET_ITEM.set(token);
    let token = view.play_to_server_typed::<Connect>(PayloadId("create:gauge_connect".into()), |c, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let (Some(from), Some(to)) = (PanelPos::decode(&c.from), PanelPos::decode(&c.to)) else { return Ok(()) };
        let Some(level) = player.level(&*host) else { return Ok(()) };
        // `maxRange() * 2`.
        if !in_range(&*host, player, to.pos, 40.0) {
            return Ok(());
        }
        if c.relocate {
            behaviour::move_to(host, level, to, from, player);
        } else {
            behaviour::add_connection(host, level, to, from);
        }
        Ok(())
    });
    let _ = CONNECT.set(token);
    let token = view.play_to_client_typed::<Open>(PayloadId("create:gauge_open".into()), |o, _cx| {
        if let Some(at) = PanelPos::decode(&o.at) {
            *PENDING_OPEN.lock().unwrap() = Some((at, o.kind.0, o.recipe.clone()));
        }
        Ok(())
    });
    let _ = OPEN.set(token);
    let token = view.play_to_client_typed::<Effect>(PayloadId("create:gauge_effect".into()), |e, _cx| {
        if let (Some(from), Some(to)) = (PanelPos::decode(&e.from), PanelPos::decode(&e.to)) {
            super::render::effect(from, to, e.success);
        }
        Ok(())
    });
    let _ = EFFECT.set(token);
}

/// The client asks to connect or relocate (`FactoryPanelConnectionPacket`): `to`'s panel takes
/// `from` as an input, or (relocating) the panel at `to` moves to `from`.
pub fn send_connect(host: &mut dyn ClientHost, from: PanelPos, to: PanelPos, relocate: bool) {
    if let Some(t) = CONNECT.get() {
        let _ = t.send(host, &Connect { from: from.encode(), to: to.encode(), relocate });
    }
}

fn receive_configure(host: &mut dyn ServerHost, player: PlayerRef, c: &Configure) {
    let Some(at) = PanelPos::decode(&c.at) else { return };
    let Some(level) = player.level(&*host) else { return };
    if !in_range(&*host, player, at.pos, 20.0) {
        return;
    }
    let inputs = c
        .inputs
        .split(',')
        .filter_map(|e| {
            let (p, n) = e.split_once('=')?;
            Some((PanelPos::decode(p)?, n.trim().parse().ok()?))
        })
        .collect();
    let craft = if c.craft.is_empty() {
        Vec::new()
    } else {
        c.craft
            .split(';')
            .map(|id| (!id.is_empty()).then(|| items::stack_of(&*host, id, 1)).flatten())
            .collect()
    };
    let config = behaviour::Config {
        address: c.address.chars().take(64).collect(),
        inputs,
        craft,
        output: c.output.0.clamp(1, 64),
        promise_interval: c.promise_interval.0.clamp(-1, 30),
        remove: PanelPos::decode(&c.remove),
        clear_promises: c.clear_promises,
        reset: c.reset,
        redstone_reset: c.redstone_reset,
    };
    behaviour::configure(host, level, at, config);
}

/// `openMenu` of the "item to monitor" screen.
pub fn open_set_item(host: &mut dyn ServerHost, player: PlayerRef, at: PanelPos) {
    if let Some(t) = OPEN.get() {
        let _ = t.send(host, player, &Open { at: at.encode(), kind: VarInt(1), recipe: String::new() });
    }
}

/// `displayScreen` of the gauge's screen, with the crafting recipe that fits its inputs.
pub fn open_panel(host: &mut dyn ServerHost, player: PlayerRef, at: PanelPos) {
    let recipe = player.level(&*host).map(|l| recipe_for(&*host, l, at)).unwrap_or_default();
    if let Some(t) = OPEN.get() {
        let _ = t.send(host, player, &Open { at: at.encode(), kind: VarInt(0), recipe });
    }
}

/// `searchForCraftingRecipe` + `convertRecipeToPackageOrderContext(.., false)`, encoded for
/// [`Open::recipe`].
fn recipe_for(host: &dyn ServerHost, level: mod_api::LevelRef, at: PanelPos) -> String {
    let Some(ps) = behaviour::panels_at(host, level, at.pos) else { return String::new() };
    let p = ps.get(at.slot);
    let Some(output) = p.filter_stack(host) else { return String::new() };
    if p.targeted_by.is_empty() {
        return String::new();
    }
    let output_id = output.item().id(host);
    let inputs: Vec<String> = p
        .targeted_by
        .iter()
        .filter_map(|c| behaviour::panel_at(host, level, c.from, Some((at.pos, &ps)))?.filter_stack(host))
        .map(|s| s.item().id(host))
        .collect();
    let mut distinct = inputs.clone();
    distinct.sort();
    distinct.dedup();
    let tags = HostTags(host);
    for r in host.recipes_of_type("minecraft:crafting").iter() {
        if r.id.ends_with("_manual_only") {
            continue;
        }
        let Some((result, count)) = result_of(&r.json) else { continue };
        if result != output_id {
            continue;
        }
        let kind = r.json.get("type").and_then(Value::as_str).unwrap_or("");
        // The ingredients in order, with the grid's width and height.
        let (w, h, cells): (usize, usize, Vec<Option<Ingredient>>) = match kind {
            "minecraft:crafting_shaped" => match crate::processing::crafter::pattern(&r.json) {
                Some(p) => p,
                None => continue,
            },
            "minecraft:crafting_shapeless" => {
                let Some(parsed) = recipes::parse(&r.id, &r.json) else { continue };
                let n = parsed.ingredients.len();
                (n.min(3), (n / 3 + 1).min(3), parsed.ingredients.into_iter().map(Some).collect())
            }
            _ => continue,
        };
        let mut used: Vec<&String> = Vec::new();
        let fits = cells.iter().flatten().all(|ing| match inputs.iter().find(|i| ing.test(i, &tags)) {
            Some(i) => {
                if !used.contains(&i) {
                    used.push(i);
                }
                true
            }
            None => false,
        });
        if !fits || used.len() < distinct.len() {
            continue;
        }
        // `convertRecipeToPackageOrderContext`.
        let mut grid: Vec<String> = Vec::new();
        if h == 1 {
            grid.extend(std::iter::repeat_n(String::new(), 3));
        }
        if w == 1 {
            grid.push(String::new());
        }
        for (i, cell) in cells.iter().enumerate() {
            let item = cell
                .as_ref()
                .and_then(|ing| inputs.iter().find(|s| ing.test(s, &tags)))
                .cloned()
                .unwrap_or_default();
            grid.push(item);
            if w < 3 && (i + 1) % w == 0 {
                for _ in 0..3 - w {
                    if grid.len() < 9 {
                        grid.push(String::new());
                    }
                }
            }
        }
        grid.resize(9, String::new());
        grid.truncate(9);
        return format!("{count}|{}", grid.join(";"));
    }
    String::new()
}

/// A crafting recipe's result: its item and count.
fn result_of(json: &Value) -> Option<(String, i32)> {
    let r = json.get("result")?;
    let id = r.get("id").or_else(|| r.get("item")).and_then(Value::as_str)?.to_owned();
    let count = r.get("count").and_then(Value::as_i64).unwrap_or(1) as i32;
    Some((id, count))
}

// --- The client. ---

const W: f32 = 200.0;

struct Input {
    from: PanelPos,
    stack: Option<ItemStack>,
    amount: i32,
}

struct PanelUi {
    at: PanelPos,
    restocker: bool,
    widgets: Widgets,
    address: WidgetId,
    promise: ui::ScrollInput,
    inputs: Vec<Input>,
    output: Option<ItemStack>,
    output_count: i32,
    /// The recipe's result count and grid.
    recipe: Option<(i32, Vec<Option<ItemStack>>)>,
    crafting: bool,
    send_reset: bool,
    send_redstone_reset: bool,
    pressed: bool,
}

struct SetItemUi {
    at: PanelPos,
    ghost: Option<ItemStack>,
    pressed: bool,
}

enum Ui {
    Panel(Box<PanelUi>),
    SetItem(SetItemUi),
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static PENDING_OPEN: Mutex<Option<(PanelPos, i32, String)>> = Mutex::new(None);
static PENDING_CONFIGURE: Mutex<Vec<Configure>> = Mutex::new(Vec::new());
static PENDING_SET: Mutex<Vec<SetItem>> = Mutex::new(Vec::new());
static CLOSE: Mutex<bool> = Mutex::new(false);
/// After closing: start the connection (false) or relocation (true) mode from this panel.
static START_CONNECT: Mutex<Option<(PanelPos, bool)>> = Mutex::new(None);
static SIZE: Mutex<[f32; 2]> = Mutex::new([427.0, 240.0]);

fn client_panels(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Panels> {
    let level = host.local_player().and_then(|p| p.level(host))?;
    behaviour::panels_at(host, level, pos)
}

fn stack(host: &dyn Host, id: &str) -> Option<ItemStack> {
    (!id.is_empty()).then(|| items::stack_of(host, id, 1)).flatten()
}

fn open_panel_ui(host: &dyn ClientHost, at: PanelPos, recipe: &str) -> Option<PanelUi> {
    let ps = client_panels(host, at.pos)?;
    let p = ps.get(at.slot);
    if !p.active {
        return None;
    }
    let mut widgets = Widgets::new();
    let mut f = TextField::new([0.0, 0.0, 108.0, 10.0], 64);
    f.bordered = false;
    f.text_color = 0xFF55_5555;
    f.set_value(&p.recipe_address);
    let address = widgets.add_text_field(f);
    let mut promise = ui::ScrollInput::new([0.0, 0.0, 28.0, 16.0]).with_range(-1, 31).titled(ui::lang("gui.factory_panel.promises_expire_title"));
    promise.set_state(p.promise_clearing_interval);
    let inputs = p
        .targeted_by
        .iter()
        .map(|c| Input {
            from: c.from,
            stack: client_panels(host, c.from.pos).and_then(|o| o.get(c.from.slot).filter_stack(host)),
            amount: c.amount,
        })
        .collect();
    let recipe = recipe.split_once('|').and_then(|(n, cells)| {
        let grid: Vec<Option<ItemStack>> = cells.split(';').map(|id| stack(host, id)).collect();
        Some((n.parse().ok()?, grid))
    });
    Some(PanelUi {
        at,
        restocker: ps.restocker,
        widgets,
        address,
        promise,
        inputs,
        output: p.filter_stack(host),
        output_count: p.recipe_output,
        crafting: !p.craft.is_empty() && recipe.is_some(),
        recipe,
        send_reset: false,
        send_redstone_reset: false,
        pressed: false,
    })
}

/// `sendIt`.
fn send(host: &dyn ClientHost, ui: &PanelUi, remove: Option<PanelPos>, clear_promises: bool) {
    let craft_cells = ui.recipe.as_ref().filter(|_| ui.crafting).map(|(_, g)| g.clone());
    let inputs: Vec<String> = ui
        .inputs
        .iter()
        .map(|i| {
            let amount = match (&craft_cells, &i.stack) {
                (Some(g), Some(s)) => {
                    let id = s.item().id(host);
                    g.iter().flatten().filter(|c| c.item().id(host) == id).count() as i32
                }
                _ => i.amount,
            };
            format!("{}={amount}", i.from.encode())
        })
        .collect();
    let craft = craft_cells
        .map(|g| g.iter().map(|c| c.as_ref().map(|s| s.item().id(host)).unwrap_or_default()).collect::<Vec<_>>().join(";"))
        .unwrap_or_default();
    let address = ui.widgets.text_field(ui.address).map(|f| f.value().to_owned()).unwrap_or_default();
    PENDING_CONFIGURE.lock().unwrap().push(Configure {
        at: ui.at.encode(),
        address,
        inputs: inputs.join(","),
        craft,
        output: VarInt(ui.output_count),
        promise_interval: VarInt(ui.promise.state),
        remove: remove.map(|r| r.encode()).unwrap_or_default(),
        clear_promises,
        reset: ui.send_reset,
        redstone_reset: ui.send_redstone_reset,
    });
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some((at, kind, recipe)) = PENDING_OPEN.lock().unwrap().take()
        && host.mod_screen_open("create")
    {
        let ui = if kind == 1 {
            Some(Ui::SetItem(SetItemUi { at, ghost: None, pressed: false }))
        } else {
            open_panel_ui(host, at, &recipe).map(|u| Ui::Panel(Box::new(u)))
        };
        if ui.is_none() {
            host.mod_screen_close("create");
        }
        *UI.lock().unwrap() = ui;
    }
    if std::mem::take(&mut *CLOSE.lock().unwrap()) {
        host.mod_screen_close("create");
    }
    {
        let mut guard = UI.lock().unwrap();
        if let Some(ui) = guard.as_mut() {
            let at = match ui {
                Ui::Panel(p) => p.at,
                Ui::SetItem(s) => s.at,
            };
            let gone = client_panels(host, at.pos).is_none_or(|ps| !ps.get(at.slot).active);
            // `tick`: the inputs follow the gauge's connections.
            if let Ui::Panel(p) = ui
                && let Some(ps) = client_panels(host, at.pos)
                && ps.get(at.slot).targeted_by.len() != p.inputs.len()
            {
                let own = ps.get(at.slot);
                p.inputs = own
                    .targeted_by
                    .iter()
                    .map(|c| Input {
                        from: c.from,
                        stack: client_panels(host, c.from.pos).and_then(|o| o.get(c.from.slot).filter_stack(host)),
                        amount: c.amount,
                    })
                    .collect();
                if p.inputs.is_empty() {
                    p.recipe = None;
                    p.crafting = false;
                }
            }
            if host.mod_screen() != Some("create") || gone {
                if !gone {
                    match ui {
                        Ui::Panel(p) => send(host, p, None, false),
                        Ui::SetItem(s) => PENDING_SET.lock().unwrap().push(SetItem {
                            at: s.at.encode(),
                            item: s.ghost.as_ref().map(|g| g.item().id(&*host)).unwrap_or_default(),
                        }),
                    }
                }
                *guard = None;
                drop(guard);
                if gone {
                    host.mod_screen_close("create");
                }
                if let Some((from, relocate)) = START_CONNECT.lock().unwrap().take() {
                    super::connect::start(host, from, relocate);
                }
            }
        }
    }
    let pending: Vec<Configure> = std::mem::take(&mut *PENDING_CONFIGURE.lock().unwrap());
    if let Some(token) = CONFIGURE.get() {
        for c in pending {
            let _ = token.send(host, &c);
        }
    }
    let pending: Vec<SetItem> = std::mem::take(&mut *PENDING_SET.lock().unwrap());
    if let Some(token) = SET_ITEM.get() {
        for c in pending {
            let _ = token.send(host, &c);
        }
    }
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

fn panel_size(restocker: bool) -> [f32; 2] {
    let top = if restocker { textures::FACTORY_GAUGE_RESTOCK.h } else { textures::FACTORY_GAUGE_RECIPE.h };
    [W, top + textures::FACTORY_GAUGE_BOTTOM.h]
}

fn origin(size: [f32; 2], window: [f32; 2]) -> [f32; 2] {
    [((size[0] - window[0]) / 2.0).floor(), ((size[1] - window[1]) / 2.0).floor()]
}

struct Buttons {
    confirm: ui::IconButton,
    delete: ui::IconButton,
    new_input: Option<ui::IconButton>,
    relocate: Option<ui::IconButton>,
    craft: Option<ui::IconButton>,
}

fn buttons(x: f32, y: f32, ui: &PanelUi) -> Buttons {
    let [sx, sy] = panel_size(ui.restocker);
    let mut confirm = ui::IconButton::new([x + sx - 33.0, y + sy - 25.0], icons::I_CONFIRM);
    confirm.tooltip = vec![ui::lang("gui.factory_panel.save_and_close")];
    let mut delete = ui::IconButton::new([x + sx - 55.0, y + sy - 25.0], icons::I_TRASH);
    delete.tooltip = vec![ui::lang("gui.factory_panel.reset")];
    let (new_input, relocate) = if ui.restocker {
        (None, None)
    } else {
        let mut n = ui::IconButton::new([x + 31.0, y + 47.0], icons::I_ADD);
        n.tooltip = vec![ui::lang("gui.factory_panel.connect_input")];
        let mut r = ui::IconButton::new([x + 31.0, y + 67.0], icons::I_MOVE_GAUGE);
        r.tooltip = vec![ui::lang("gui.factory_panel.relocate")];
        (Some(n), Some(r))
    };
    let craft = ui.recipe.as_ref().map(|_| {
        let mut b = ui::IconButton::new([x + 31.0, y + 27.0], icons::I_3X3);
        b.tooltip = vec![ui::lang("gui.factory_panel.activate_crafting")];
        b.green = ui.crafting;
        b
    });
    Buttons { confirm, delete, new_input, relocate, craft }
}

fn input_at(x: f32, y: f32, restocker: bool, slot: usize) -> [f32; 2] {
    if restocker {
        [x + 88.0, y + 12.0 + (slot / 3) as f32 * 20.0]
    } else {
        [x + 68.0 + (slot % 3) as f32 * 20.0, y + 28.0 + (slot / 3) as f32 * 20.0]
    }
}

fn name(host: &dyn Host, s: &ItemStack) -> String {
    s.display_name_plain(host).unwrap_or_else(|| s.item().id(host))
}

fn gray(key: &str) -> Text {
    ui::colored(ui::lang(key), 0xAAAAAA, false)
}

fn dark(key: &str) -> Text {
    ui::colored(ui::lang(key), 0x555555, true)
}

fn header(t: Text) -> Text {
    ui::colored(t, ui::HEADER_RGB, false)
}

fn gauge_stack(host: &dyn Host) -> Option<ItemStack> {
    items::stack_of(host, panel::GAUGE, 1)
}

fn default_box(host: &dyn Host) -> Option<ItemStack> {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(crate::packages::boxes::package::STYLES[0].id.into()));
    nbt.insert("count".into(), Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let [sw, sh] = draw.size();
    *SIZE.lock().unwrap() = [sw, sh];
    draw.fill_gradient([0.0, 0.0, sw, sh], 0xC010_1010, 0xD010_1010);
    match ui {
        Ui::Panel(p) => render_panel(host, draw, mouse, [sw, sh], p),
        Ui::SetItem(s) => render_set_item(host, draw, mouse, [sw, sh], s),
    }
}

fn render_panel(host: &dyn ClientHost, draw: &mut dyn mod_api::DrawContext, mouse: [f32; 2], size: [f32; 2], ui: &mut PanelUi) {
    let window = panel_size(ui.restocker);
    let [x, y] = origin(size, window);
    let mut tip: Vec<Text> = Vec::new();
    let ps = client_panels(host, ui.at.pos);
    let own = ps.as_ref().map(|ps| ps.get(ui.at.slot).clone()).unwrap_or_default();
    let filter = own.filter_stack(host);
    // `renderWindow`.
    let bg = if ui.restocker { textures::FACTORY_GAUGE_RESTOCK } else { textures::FACTORY_GAUGE_RECIPE };
    if ui.restocker {
        textures::FACTORY_GAUGE_RECIPE.draw(draw, [x, y - 16.0]);
    }
    bg.draw(draw, [x, y]);
    textures::FACTORY_GAUGE_BOTTOM.draw(draw, [x, y + bg.h]);
    let mut slot = 0;
    if let (true, Some((_, grid))) = (ui.crafting, ui.recipe.as_ref()) {
        for cell in grid {
            let at = input_at(x, y, false, slot);
            slot += 1;
            if let Some(s) = cell {
                draw.item_stack(s, at, 16.0);
            }
            if ui::inside(mouse, [at[0] - 2.0, at[1] - 2.0, 20.0, 20.0]) {
                tip = vec![header(ui::lang("gui.factory_panel.crafting_input")), gray("gui.factory_panel.crafting_input_tip"), gray("gui.factory_panel.crafting_input_tip_1")];
            }
        }
    } else {
        for input in &ui.inputs {
            let at = input_at(x, y, ui.restocker, slot);
            slot += 1;
            if let Some(s) = &input.stack {
                draw.item_stack(s, at, 16.0);
                if !ui.restocker {
                    draw.gui_draw_item_with(s, at, Some(&input.amount.to_string()));
                }
            }
            if ui::inside(mouse, [at[0] - 2.0, at[1] - 2.0, 20.0, 20.0]) {
                tip = match &input.stack {
                    None => vec![header(ui::lang("gui.factory_panel.empty_panel")), dark("gui.factory_panel.left_click_disconnect")],
                    Some(s) => vec![
                        header(Text::translate("create.gui.factory_panel.sending_item".to_owned(), vec![Text::literal(format!("{} x{}", name(host, s), input.amount))])),
                        dark("gui.factory_panel.scroll_to_change_amount"),
                        dark("gui.factory_panel.left_click_disconnect"),
                    ],
                };
            }
        }
        if ui.inputs.is_empty() && !ui.restocker {
            let at = input_at(x, y, false, 0);
            if mouse[1] > at[1] && mouse[1] < at[1] + 60.0 && mouse[0] > at[0] && mouse[0] < at[0] + 60.0 {
                tip = vec![
                    header(ui::lang("gui.factory_panel.unconfigured_input")),
                    gray("gui.factory_panel.unconfigured_input_tip"),
                    gray("gui.factory_panel.unconfigured_input_tip_1"),
                ];
            }
        }
    }
    if ui.restocker {
        let at = input_at(x, y, true, slot);
        if let Some(s) = &filter {
            draw.item_stack(s, at, 16.0);
            if ui::inside(mouse, [at[0] - 2.0, at[1] - 2.0, 20.0, 20.0]) {
                tip = vec![
                    header(Text::translate("create.gui.factory_panel.sending_item".to_owned(), vec![Text::literal(name(host, s))])),
                    gray("gui.factory_panel.sending_item_tip"),
                    gray("gui.factory_panel.sending_item_tip_1"),
                ];
            }
        }
    } else {
        let at = [x + 160.0, y + 48.0];
        if let Some(s) = &ui.output {
            draw.item_stack(s, at, 16.0);
            draw.gui_draw_item_with(s, at, Some(&ui.output_count.to_string()));
            if ui::inside(mouse, [at[0] - 1.0, at[1] - 1.0, 18.0, 18.0]) {
                let mut t = vec![
                    header(Text::translate("create.gui.factory_panel.expected_output".to_owned(), vec![Text::literal(format!("{} x{}", name(host, s), ui.output_count))])),
                    gray("gui.factory_panel.expected_output_tip"),
                    gray("gui.factory_panel.expected_output_tip_1"),
                ];
                if !ui.crafting {
                    t.push(dark("gui.factory_panel.expected_output_tip_2"));
                }
                tip = t;
            }
        }
    }
    let address_rect = [x + 36.0, y + window[1] - 51.0, 108.0, 10.0];
    if let Some(f) = ui.widgets.text_field_mut(ui.address) {
        f.rect = address_rect;
    }
    let _ = ui.widgets.draw(draw, host, mouse);
    if ui::inside(mouse, address_rect) && ui.widgets.focused().is_none() {
        let value = ui.widgets.text_field(ui.address).map(|f| f.value().to_owned()).unwrap_or_default();
        let kind = if ui.restocker { "restocker" } else { "recipe" };
        tip = if value.trim().is_empty() {
            vec![
                header(ui::lang(&format!("gui.factory_panel.{kind}_address"))),
                gray(&format!("gui.factory_panel.{kind}_address_tip")),
                gray(&format!("gui.factory_panel.{kind}_address_tip_1")),
                dark("gui.schedule.lmb_edit"),
            ]
        } else {
            vec![header(ui::lang(&format!("gui.factory_panel.{kind}_address_given"))), ui::colored(Text::literal(format!("'{value}'")), 0xAAAAAA, false)]
        };
    }
    let title = ui::plain(host, &ui::lang(if ui.restocker { "gui.factory_panel.title_as_restocker" } else { "gui.factory_panel.title_as_recipe" }));
    let tw = draw.text_width(&title);
    draw.text(&title, [x + 97.0 - (tw / 2.0).floor(), y + if ui.restocker { -12.0 } else { 4.0 }], 0xFF3D_3C48, false);
    let preview_y = if ui.restocker { 0.0 } else { 60.0 };
    if let Some(g) = gauge_stack(host) {
        draw.item_stack(&g, [x + 195.0 - 8.0, y + 55.0 + preview_y - 8.0], 64.0);
    }
    if let Some(s) = &filter {
        draw.item_stack(s, [x + 214.0 - 5.0, y + 68.0 + preview_y - 5.0], 26.0);
    }
    if !own.targeted_by_links.is_empty() {
        let at = [x + 9.0, y + window[1] - 24.0];
        textures::FROGPORT_SLOT.draw(draw, [at[0] - 1.0, at[1] - 1.0]);
        if let Some(link) = items::stack_of(host, "create:redstone_link", 1) {
            draw.item_stack(&link, at, 16.0);
        }
        if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
            tip = vec![header(ui::lang("gui.factory_panel.has_link_connections")), dark("gui.factory_panel.left_click_disconnect")];
        }
    }
    // The promise expiry input.
    ui.promise.rect = [x + 97.0, y + window[1] - 24.0, 28.0, 16.0];
    ui.promise.title = Some(ui::lang(if ui.promise.state == -1 { "gui.factory_panel.promises_do_not_expire" } else { "gui.factory_panel.promises_expire_title" }));
    let state = ui.promise.state;
    let label = if state == -1 { " /".to_owned() } else if state == 0 { "30s".to_owned() } else { format!("{state}m") };
    draw.text(&label, [ui.promise.rect[0] + 3.0, ui.promise.rect[1] + 4.0], 0xFFEE_EEEE, true);
    if ui.promise.hovered(mouse) {
        tip = ui.promise.tooltip();
    }
    let at = [x + 68.0, y + window[1] - 24.0];
    let promised = own.last_promised;
    if let Some(b) = default_box(host) {
        draw.item_stack(&b, at, 16.0);
        draw.gui_draw_item_with(&b, at, Some(&promised.to_string()));
    }
    if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
        tip = if promised == 0 {
            let kind = if ui.restocker { "restocker" } else { "recipe" };
            vec![
                header(ui::lang("gui.factory_panel.no_open_promises")),
                gray(&format!("gui.factory_panel.{kind}_promises_tip")),
                gray(&format!("gui.factory_panel.{kind}_promises_tip_1")),
                gray("gui.factory_panel.promise_prevents_oversending"),
            ]
        } else {
            vec![
                header(ui::lang("gui.factory_panel.promised_items")),
                Text::literal(format!("{} x{promised}", filter.as_ref().map(|s| name(host, s)).unwrap_or_default())),
                dark("gui.factory_panel.left_click_reset"),
            ]
        };
    }
    let pressed = ui.pressed;
    let b = buttons(x, y, ui);
    for btn in [Some(&b.confirm), Some(&b.delete), b.new_input.as_ref(), b.relocate.as_ref(), b.craft.as_ref()].into_iter().flatten() {
        btn.draw(draw, mouse, pressed);
        if btn.hovered(mouse) && !btn.tooltip.is_empty() {
            tip = btn.tooltip.clone();
        }
    }
    ui::tooltip(draw, &tip, mouse);
}

fn set_item_layout(size: [f32; 2]) -> ([f32; 2], f32, f32) {
    let bg = textures::FACTORY_GAUGE_SET_ITEM;
    let window = [bg.w, bg.h + textures::PLAYER_INVENTORY.h];
    let o = origin(size, window);
    (o, bg.w, bg.h)
}

fn render_set_item(host: &dyn ClientHost, draw: &mut dyn mod_api::DrawContext, mouse: [f32; 2], size: [f32; 2], ui: &mut SetItemUi) {
    let ([x, y], bw, bh) = set_item_layout(size);
    textures::FACTORY_GAUGE_SET_ITEM.draw(draw, [x - 5.0, y]);
    let inv_at = [x + 5.0, y + 94.0];
    ui::player_inventory(draw, inv_at);
    let title = ui::plain(host, &ui::lang("gui.factory_panel.place_item_to_monitor"));
    let tw = draw.text_width(&title);
    draw.text(&title, [x + (bw / 2.0).floor() - (tw / 2.0).floor() - 5.0, y + 4.0], 0xFF3D_3C48, false);
    if let Some(g) = gauge_stack(host) {
        draw.item_stack(&g, [x + 180.0, y + 48.0], 48.0);
    }
    let mut tip = Vec::new();
    let inv = host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default();
    for (i, s) in inv.iter().enumerate().take(36) {
        if ui::item_slot(draw, Some(s), ui::player_slot(inv_at, i), mouse) {
            tip = vec![s.display_name(host).unwrap_or_else(|| Text::literal(s.item().id(host)))];
        }
    }
    let ghost_at = [x + 74.0, y + 28.0];
    if ui::ghost_slot(draw, ui.ghost.as_ref(), ghost_at, mouse, None)
        && let Some(s) = &ui.ghost
    {
        tip = vec![s.display_name(host).unwrap_or_else(|| Text::literal(s.item().id(host)))];
    }
    let confirm = ui::IconButton::new([x + bw - 40.0, y + bh - 25.0], icons::I_CONFIRM);
    confirm.draw(draw, mouse, ui.pressed);
    ui::tooltip(draw, &tip, mouse);
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return Flow::Continue };
    let mouse = event.screen.mouse;
    let size = *SIZE.lock().unwrap();
    match ui {
        Ui::SetItem(s) => {
            s.pressed = true;
            let ([x, y], bw, bh) = set_item_layout(size);
            let confirm = ui::IconButton::new([x + bw - 40.0, y + bh - 25.0], icons::I_CONFIRM);
            if confirm.clicked(mouse, event.button) {
                *CLOSE.lock().unwrap() = true;
                return Flow::Cancel;
            }
            if ui::inside(mouse, [x + 74.0, y + 28.0, 16.0, 16.0]) {
                s.ghost = None;
                return Flow::Cancel;
            }
            let inv = host.local_player().and_then(|p| p.inventory(host)).unwrap_or_default();
            let inv_at = [x + 5.0, y + 94.0];
            for (i, st) in inv.iter().enumerate().take(36) {
                let at = ui::player_slot(inv_at, i);
                if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) {
                    let mut one = st.clone();
                    let _ = one.set_count(1);
                    s.ghost = Some(one);
                    return Flow::Cancel;
                }
            }
            Flow::Cancel
        }
        Ui::Panel(p) => {
            p.pressed = true;
            let window = panel_size(p.restocker);
            let [x, y] = origin(size, window);
            if p.widgets.mouse_pressed(host, mouse, event.button, event.modifiers).handled() {
                return Flow::Cancel;
            }
            let b = buttons(x, y, p);
            if b.confirm.clicked(mouse, event.button) {
                *CLOSE.lock().unwrap() = true;
                return Flow::Cancel;
            }
            if b.delete.clicked(mouse, event.button) {
                p.send_reset = true;
                *CLOSE.lock().unwrap() = true;
                return Flow::Cancel;
            }
            if b.new_input.as_ref().is_some_and(|n| n.clicked(mouse, event.button)) {
                *START_CONNECT.lock().unwrap() = Some((p.at, false));
                *CLOSE.lock().unwrap() = true;
                return Flow::Cancel;
            }
            if b.relocate.as_ref().is_some_and(|n| n.clicked(mouse, event.button)) {
                *START_CONNECT.lock().unwrap() = Some((p.at, true));
                *CLOSE.lock().unwrap() = true;
                return Flow::Cancel;
            }
            if let Some(c) = &b.craft
                && c.clicked(mouse, event.button)
            {
                p.crafting = !p.crafting;
                if p.crafting
                    && let Some((n, _)) = &p.recipe
                {
                    p.output_count = *n;
                }
                return Flow::Cancel;
            }
            if !p.crafting {
                for i in 0..p.inputs.len() {
                    let at = input_at(x, y, false, i);
                    if ui::inside(mouse, [at[0], at[1], 16.0, 16.0]) && !p.restocker {
                        let from = p.inputs[i].from;
                        send(host, p, Some(from), false);
                        let _ = host.play_local_sound(&mod_api::SoundPlay::ui("minecraft:ui.button.click").with_pitch(0.25), 0);
                        return Flow::Cancel;
                    }
                }
            }
            if ui::inside(mouse, [x + 68.0, y + window[1] - 24.0, 16.0, 16.0]) {
                send(host, p, None, true);
                return Flow::Cancel;
            }
            if ui::inside(mouse, [x + 9.0, y + window[1] - 24.0, 16.0, 16.0]) {
                p.send_redstone_reset = true;
                send(host, p, None, false);
                p.send_redstone_reset = false;
                return Flow::Cancel;
            }
            Flow::Cancel
        }
    }
}

pub fn mouse_released(_host: &dyn ClientHost) {
    match UI.lock().unwrap().as_mut() {
        Some(Ui::Panel(p)) => p.pressed = false,
        Some(Ui::SetItem(s)) => s.pressed = false,
        None => {}
    }
}

pub fn scrolled(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(Ui::Panel(p)) = guard.as_mut() else { return Flow::Cancel };
    let mouse = event.screen.mouse;
    let size = *SIZE.lock().unwrap();
    let [x, y] = origin(size, panel_size(p.restocker));
    let shift = event.modifiers & 1 != 0;
    let dy = event.scroll[1] as f32;
    if p.promise.scrolled(host, mouse, dy, shift) {
        return Flow::Cancel;
    }
    if p.crafting || dy == 0.0 {
        return Flow::Cancel;
    }
    let step = if shift { 10 } else { 1 } * dy.signum() as i32;
    for i in 0..p.inputs.len() {
        let at = input_at(x, y, false, i);
        if ui::inside(mouse, [at[0], at[1] - 2.0, 16.0, 16.0]) {
            if p.inputs[i].stack.is_some() {
                p.inputs[i].amount = (p.inputs[i].amount + step).clamp(1, 64);
            }
            return Flow::Cancel;
        }
    }
    if !p.restocker && ui::inside(mouse, [x + 160.0, y + 48.0, 16.0, 16.0]) {
        p.output_count = (p.output_count + step).clamp(1, 64);
    }
    Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(Ui::Panel(p)) = guard.as_mut() else { return Flow::Continue };
    if event.key == "key.keyboard.escape" {
        return Flow::Continue;
    }
    if event.key == "key.keyboard.enter" {
        p.widgets.set_focus(host, None);
        return Flow::Cancel;
    }
    let focused = p.widgets.focused().is_some();
    let handled = p.widgets.key_pressed(host, event.key, event.modifiers).handled();
    if handled || focused { Flow::Cancel } else { Flow::Continue }
}

pub fn char_typed(host: &dyn ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut guard = UI.lock().unwrap();
    let Some(Ui::Panel(p)) = guard.as_mut() else { return Flow::Continue };
    if p.widgets.char_typed(host, event.c).handled() { Flow::Cancel } else { Flow::Continue }
}
