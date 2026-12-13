//! The cannon on the client: the renderer (`SchematicannonRenderer`: the connector and pipe
//! aimed at the current target, recoil, blocks in flight, the cloud puff) and the screen
//! (`SchematicannonScreen`). The background and labels come from the block entity's
//! `screen_draw`; the buttons, which need the mouse, from the feature's `screen_render`. A
//! click on a cannon remembers where it is, so the screen's options name it.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockEntitySubmitEvent, ClientHost, Compound, HostSide, ItemStack, Tag, Text};

use super::data;
use super::entity::{get_compound, get_f32, get_i32, get_pos, get_str};
use crate::kinetics::geometry::Dir;
use crate::ui::{self, icons, textures, IconButton};

/// The cannon last clicked by this client.
static CANNON: Mutex<Option<[i32; 3]>> = Mutex::new(None);
/// The menu's data slots as last drawn.
static DATA: Mutex<[i32; data::COUNT]> = Mutex::new([0; data::COUNT]);
/// What the renderer last saw of each cannon, for the screen: the missing item, whether a
/// schematic is in.
static VIEWS: Mutex<Option<HashMap<[i32; 3], View>>> = Mutex::new(None);
/// Each cannon's target as last drawn and the one before it, with the game time it changed
/// (`previousTarget`).
static TARGETS: Mutex<Option<HashMap<[i32; 3], Aim>>> = Mutex::new(None);
type Aim = ([i32; 3], [i32; 3], i64);
/// Launches whose puff was queued (cannon, launch time, target).
static PUFFED: Mutex<Vec<Launch>> = Mutex::new(Vec::new());
type Launch = ([i32; 3], i64, [i32; 3]);
/// Clouds to add in the next client tick (the renderer can't add particles).
static CLOUDS: Mutex<Vec<([f64; 3], [f64; 3])>> = Mutex::new(Vec::new());
/// Options to send in the next client tick.
static OUTBOX: Mutex<Vec<([i32; 3], i32, bool)>> = Mutex::new(Vec::new());
/// Whether the placement settings are shown (`showSettingsIndicator`).
static SETTINGS: Mutex<bool> = Mutex::new(false);
/// The confirm button closes the screen in the next client tick.
static CLOSE: Mutex<bool> = Mutex::new(false);

#[derive(Clone, Default)]
struct View {
    missing: Option<Compound>,
    schematic: bool,
}

const TITLE_COLOR: u32 = 0xFF50_5050;
const STATUS_COLOR: u32 = 0xFFDD_EEFF;

pub fn right_click_block(host: HostSide, event: &mut mod_api::RightClickBlockEvent<'_>) {
    let HostSide::Client(h) = host else { return };
    let click = event.click;
    let Some(level) = h.level(h.dimension()) else { return };
    let Some(state) = level.block_state(&*h, click.pos) else { return };
    if h.block_state_string(state).is_some_and(|s| s.starts_with(super::ID)) {
        *CANNON.lock().unwrap() = Some(click.pos);
    }
}

fn rand() -> f64 {
    static SEED: Mutex<u64> = Mutex::new(0x2545_F491_4F6C_DD1D);
    let mut s = SEED.lock().unwrap();
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    (*s >> 11) as f64 / (1u64 << 53) as f64
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if std::mem::take(&mut *CLOSE.lock().unwrap()) {
        let _ = host.close_screen();
    }
    if let Some(options) = crate::fx::options("minecraft:cloud") {
        for (at, v) in std::mem::take(&mut *CLOUDS.lock().unwrap()) {
            crate::fx::add(host, &options, at, v);
        }
    }
    if let Some(send) = super::SEND_CONFIGURE.get() {
        for (pos, option, set) in std::mem::take(&mut *OUTBOX.lock().unwrap()) {
            let _ = send.send(host, &super::Configure { pos: pos.to_vec(), option, set });
        }
    }
}

// --- The renderer. ---

struct Flying {
    total: i32,
    launched: i64,
    target: [i32; 3],
    block: Option<(String, Vec<(String, String)>)>,
    stack: Option<Compound>,
}

fn read_flying(nbt: &Compound) -> Vec<Flying> {
    let Some(Tag::List(list)) = nbt.get(&"FlyingBlocks".into()) else { return Vec::new() };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let target = get_pos(c, "Target")?;
            let launched = match c.get(&"HorizonLaunched".into()) {
                Some(Tag::Long(v)) => *v,
                _ => return None,
            };
            let block = get_compound(c, "BlockState").map(|s| {
                let name = get_str(s, "Name");
                let props = get_compound(s, "Properties")
                    .map(|p| {
                        p.iter()
                            .filter_map(|(k, v)| match v {
                                Tag::String(v) => Some((k.to_string_lossy(), v.to_string_lossy())),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                (name, props)
            });
            let block = match (block, c.get(&"Length".into())) {
                // `LaunchedItem.ForBelt` flies as a shaft.
                (Some(_), Some(_)) => Some(("create:shaft".to_owned(), Vec::new())),
                (b, _) => b,
            };
            Some(Flying { total: get_i32(c, "TotalTicks").max(1), launched, target, block, stack: get_compound(c, "Stack").cloned() })
        })
        .collect()
}

/// `getCannonAngles`: yaw and pitch towards the target (between the last two, by `partial`),
/// or the default yaw and 40.
fn angles(pos: [i32; 3], target: Option<[f64; 3]>, default_yaw: f32) -> (f32, f32) {
    let Some(t) = target else { return (default_yaw, 40.0) };
    let d = [t[0] - f64::from(pos[0]), t[1] - f64::from(pos[1]), t[2] - f64::from(pos[2])];
    let yaw = d[0].atan2(d[2]).to_degrees();
    let distance = ((d[0] * d[0] + d[2] * d[2]) as f32).sqrt() as f64;
    let pitch = distance.atan2(d[1] * 3.0 + distance * 2.0).to_degrees() + 10.0;
    (yaw as f32, pitch as f32)
}

pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = &event.entity.nbt;
    let pos = event.pos;
    let draw = &mut *event.draw;
    let partial = draw.partial();
    let time = draw.game_time();
    let default_yaw = get_f32(nbt, "DefaultYaw");
    {
        let mut views = VIEWS.lock().unwrap();
        views.get_or_insert_with(HashMap::new).insert(
            pos,
            View { missing: get_compound(nbt, "MissingItem").cloned(), schematic: matches!(nbt.get(&"HorizonSchematic".into()), Some(Tag::Byte(b)) if *b != 0) },
        );
    }
    // The target, and the one before it.
    let target = get_compound(nbt, "Printer").and_then(super::printer::client_target);
    let aim = target.map(|t| {
        let mut targets = TARGETS.lock().unwrap();
        let map = targets.get_or_insert_with(HashMap::new);
        let entry = map.entry(pos).or_insert((t, t, time));
        if entry.1 != t {
            *entry = (entry.1, t, time);
        }
        let (prev, cur, at) = *entry;
        let f = if at == time { f64::from(partial) } else { 1.0 };
        [0, 1, 2].map(|i| f64::from(prev[i]) + f64::from(cur[i] - prev[i]) * f)
    });
    let (yaw, pitch) = angles(pos, aim, default_yaw);
    let flying = read_flying(nbt);
    // `getRecoil`.
    let mut recoil = 0.0f32;
    for f in &flying {
        let left = f.total as i64 - (time - f.launched);
        if left <= 0 {
            continue;
        }
        let rem = left as f32 + 1.0 - partial;
        if rem > (f.total - 10) as f32 {
            recoil = recoil.max(rem - f.total as f32 + 10.0);
        }
    }
    let models = &crate::features::shared().models;
    if let Some(model) = models.get("schematicannon_connector", Dir::Up) {
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], yaw + 90.0, [0.5, 0.0, 0.5]);
        let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
    if let Some(model) = models.get("schematicannon_pipe", Dir::Up) {
        let pivot = [0.5, 0.9375, 0.5];
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], yaw + 90.0, pivot);
        draw.rotate_about([0.0, 0.0, 1.0], pitch, pivot);
        draw.translate([0.0, -recoil / 100.0, 0.0]);
        let _ = draw.terrain_model(model, mod_api::TerrainModelOptions::default());
        draw.pop();
    }
    // `renderLaunchedBlocks`.
    for f in &flying {
        let left = f.total as i64 - (time - f.launched);
        if left <= 0 {
            continue;
        }
        let rem = left as f32 + 1.0 - partial;
        let progress = (f.total as f32 - rem) / f.total as f32;
        let progress = progress.clamp(0.0, 1.0) as f64;
        let start = [0.5, 1.5, 0.5];
        let target = [0, 1, 2].map(|i| f64::from(f.target[i] - pos[i]) + 0.5);
        let dist = [0, 1, 2].map(|i| target[i] - start[i]);
        let y_diff = target[1] - start[1];
        let throw = (dist[0] * dist[0] + dist[1] * dist[1] + dist[2] * dist[2]).sqrt() * 0.6 + y_diff;
        let dir = [dist[0], dist[1] + throw, dist[2]];
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let offset = if len < 1e-4 { [0.0; 3] } else { dir.map(|v| v / len * 2.0) };
        let start = [0, 1, 2].map(|i| start[i] + offset[i]);
        let y_diff = target[1] - start[1];
        let xz = [(target[0] - start[0]) * progress, 0.0, (target[2] - start[2]) * progress];
        let y = 2.0 * (1.0 - progress) * progress * throw + progress * progress * y_diff;
        let at = [xz[0] + 0.5 + offset[0], y + 1.5 + offset[1], xz[2] + 0.5 + offset[2]];
        draw.push();
        draw.translate(at.map(|v| v as f32));
        let spin = 360.0 * progress as f32;
        draw.rotate_about([0.0, 1.0, 0.0], spin, [0.125; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], spin, [0.125; 3]);
        match &f.block {
            Some((name, props)) => {
                draw.scale([0.3; 3]);
                if let Some(key) = host.block_key(name) {
                    let props: Vec<(&str, &str)> = props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                    draw.block(key, &props);
                }
            }
            None => {
                draw.scale([1.2; 3]);
                if let Some(stack) = f.stack.as_ref().and_then(|s| ItemStack::from_nbt(host, s)) {
                    draw.item(&stack, mod_api::ItemDisplayContext::Ground, None, 0);
                }
            }
        }
        draw.pop();
        // The puff when it leaves (`firstRenderTick`).
        if left == f.total as i64 {
            let mut puffed = PUFFED.lock().unwrap();
            let key = (pos, f.launched, f.target);
            if !puffed.contains(&key) {
                puffed.push(key);
                if puffed.len() > 64 {
                    puffed.remove(0);
                }
                let base = [0, 1, 2].map(|i| f64::from(pos[i]) + start[i] - 0.5);
                let s = [offset[0] * 0.01, (offset[1] + 1.0) * 0.01, offset[2] * 0.01];
                let mut clouds = CLOUDS.lock().unwrap();
                for _ in 0..10 {
                    let r = [rand() - s[0] * 40.0, rand() - s[1] * 40.0, rand() - s[2] * 40.0];
                    clouds.push(([base[0] + r[0], base[1] + r[1], base[2] + r[2]], s));
                }
            }
        }
    }
}

// --- The screen. ---

fn open(screen: &mod_api::ScreenView<'_>) -> bool {
    screen.menu == Some(super::MENU)
}

fn view() -> View {
    let Some(pos) = *CANNON.lock().unwrap() else { return View::default() };
    VIEWS.lock().unwrap().as_ref().and_then(|m| m.get(&pos).cloned()).unwrap_or_default()
}

fn status_of(data: &[i32; data::COUNT]) -> &'static str {
    super::STATUSES.get(data[data::STATUS] as usize).copied().unwrap_or("idle")
}

fn partial_sprite(draw: &mut dyn mod_api::DrawContext, t: ui::Tex, at: [f32; 2], fraction: f32) {
    let w = (t.w * fraction.clamp(0.0, 1.0)).floor();
    if w > 0.0 {
        draw.sprite(t.sheet, [t.x, t.y, w, t.h], [at[0], at[1], w, t.h], None);
    }
}

/// `renderBg`.
pub fn draw_background(host: &dyn ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
    let draw = &mut *event.draw;
    let mut d = [0; data::COUNT];
    for (i, v) in d.iter_mut().enumerate() {
        *v = event.data.get(i).copied().unwrap_or(0);
    }
    *DATA.lock().unwrap() = d;
    let [x, y] = event.origin;
    let top = textures::SCHEMATICANNON_TOP;
    let bottom = textures::SCHEMATICANNON_BOTTOM;
    ui::player_inventory(draw, [x + 29.0, y + top.h + bottom.h + 2.0]);
    top.draw(draw, [x, y]);
    bottom.draw(draw, [x, y + top.h]);
    textures::SCHEMATIC_TITLE.draw(draw, [x, y - 2.0]);
    partial_sprite(draw, textures::SCHEMATICANNON_PROGRESS, [x + 44.0, y + 64.0], d[data::PROGRESS] as f32 / 1000.0);
    if d[data::FLAGS] & 1 != 0 {
        textures::SCHEMATICANNON_FUEL_CREATIVE.draw(draw, [x + 36.0, y + 19.0]);
    } else {
        let per = super::entity::SHOTS_PER_GUNPOWDER as f32;
        partial_sprite(draw, textures::SCHEMATICANNON_FUEL, [x + 36.0, y + 19.0], d[data::FUEL] as f32 / per);
    }
    partial_sprite(draw, textures::SCHEMATICANNON_CHECKLIST_PROGRESS, [x + 154.0, y + 20.0], d[data::PAPER] as f32 / 1000.0);
    let v = view();
    if v.schematic {
        textures::SCHEMATICANNON_HIGHLIGHT.draw(draw, [x + 10.0, y + 60.0]);
    }
    if let Some(key) = host.item_key(&mod_api::Identifier::parse(super::ID).unwrap_or_else(|_| unreachable!()))
        && let Some(stack) = ItemStack::new(key, 1)
    {
        draw.item_stack(&stack, [x + top.w, y + top.h + bottom.h - 48.0], 80.0);
    }
    let title = ui::plain(host, &Text::translate("block.create.schematicannon", Vec::new()));
    let w = draw.text_width(&title);
    draw.text(&title, [x + ((top.w - 8.0 - w) / 2.0).floor(), y + 2.0], TITLE_COLOR, false);
    let status = status_of(&d);
    let msg = ui::plain(host, &ui::lang(&format!("schematicannon.status.{status}")));
    let mut width = draw.text_width(&msg);
    if let Some(stack) = v.missing.as_ref().and_then(|m| ItemStack::from_nbt(host, m)) {
        width += 16.0;
        draw.item_stack(&stack, [x + 128.0, y + 49.0], 16.0);
    }
    let left = x + 103.0 - (width / 2.0).floor();
    draw.text(&msg, [left, y + 53.0], STATUS_COLOR, true);
    if status == "schematicErrored" {
        let more = ui::plain(host, &ui::lang("schematicannon.status.schematicErroredCheckLogs"));
        draw.text(&more, [left, y + 65.0], STATUS_COLOR, true);
    }
}

struct Buttons {
    play: IconButton,
    pause: IconButton,
    reset: IconButton,
    confirm: IconButton,
    settings: IconButton,
    replace: Vec<IconButton>,
    skip_missing: IconButton,
    skip_be: IconButton,
}

const REPLACE_KEYS: [&str; 4] = ["dontReplaceSolid", "replaceWithSolid", "replaceWithAny", "replaceWithEmpty"];

fn buttons(o: [f32; 2], d: &[i32; data::COUNT], shown: bool) -> Buttons {
    let [x, y] = o;
    let mut play = IconButton::new([x + 75.0, y + 85.0], icons::I_PLAY);
    let mut pause = IconButton::new([x + 93.0, y + 85.0], icons::I_PAUSE);
    let mut reset = IconButton::new([x + 111.0, y + 85.0], icons::I_STOP);
    match d[data::STATE] {
        1 => {
            play.active = true;
            pause.active = false;
            reset.active = true;
        }
        2 => {
            play.active = false;
            pause.active = true;
            reset.active = true;
        }
        _ => {
            play.active = true;
            pause.active = false;
            reset.active = false;
        }
    }
    let confirm = IconButton::new([x + 180.0, y + 111.0], icons::I_CONFIRM);
    let mut settings = IconButton::new([x + 8.0, y + 111.0], icons::I_PLACEMENT_SETTINGS);
    settings.tooltip = vec![ui::lang("gui.schematicannon.showOptions")];
    let flags = d[data::FLAGS];
    let mode = (flags >> 3) & 3;
    let icons = [icons::I_DONT_REPLACE, icons::I_REPLACE_SOLID, icons::I_REPLACE_ANY, icons::I_REPLACE_EMPTY];
    let replace = (0..4)
        .map(|i| {
            let mut b = IconButton::new([x + 33.0 + i as f32 * 18.0, y + 111.0], icons[i]);
            b.green = mode == i as i32;
            b.visible = shown;
            b.tooltip = vec![ui::lang(&format!("gui.schematicannon.option.{}", REPLACE_KEYS[i]))];
            b
        })
        .collect();
    let mut skip_missing = IconButton::new([x + 111.0, y + 111.0], icons::I_SKIP_MISSING);
    skip_missing.green = flags & 2 != 0;
    skip_missing.visible = shown;
    skip_missing.tooltip = vec![ui::lang("gui.schematicannon.option.skipMissing")];
    let mut skip_be = IconButton::new([x + 135.0, y + 111.0], icons::I_SKIP_BLOCK_ENTITIES);
    skip_be.green = flags & 4 == 0;
    skip_be.visible = shown;
    skip_be.tooltip = vec![ui::lang("gui.schematicannon.option.skipBlockEntities")];
    Buttons { play, pause, reset, confirm, settings, replace, skip_missing, skip_be }
}

/// Splits a translated line into lines about `width` wide (`TooltipHelper.cutTextComponent`).
fn cut(host: &dyn ClientHost, draw: &dyn mod_api::DrawContext, text: &Text, rgb: u32, width: f32) -> Vec<Text> {
    let s = ui::plain(host, text);
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if draw.text_width(&next) > width && !line.is_empty() {
            out.push(ui::colored(Text::literal(std::mem::take(&mut line)), rgb, false));
            line = word.to_owned();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(ui::colored(Text::literal(line), rgb, false));
    }
    out
}

/// `TooltipHelper.holdShift`.
fn hold_shift(shift: bool) -> Text {
    let key = ui::colored(ui::lang("tooltip.keyShift"), if shift { 0xFFFFFF } else { 0x5B6BFF }, false);
    ui::colored(Text::translate("create.tooltip.holdForDescription", vec![key]), 0x5B6BFF, false)
}

pub fn screen_render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    if !open(event.screen) {
        return;
    }
    let d = *DATA.lock().unwrap();
    let shown = *SETTINGS.lock().unwrap();
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    // The window is 22 wider than Create's, centred: its left is Create's `leftPos`.
    let o = [event.screen.rect[0], event.screen.rect[1]];
    let [x, y] = o;
    let b = buttons(o, &d, shown);
    // The play, pause and stop indicators.
    let (pi, si, ri) = match d[data::STATE] {
        1 => (textures::INDICATOR, textures::INDICATOR_YELLOW, textures::INDICATOR),
        2 => (textures::INDICATOR_GREEN, textures::INDICATOR, textures::INDICATOR),
        _ => (textures::INDICATOR, textures::INDICATOR, textures::INDICATOR_RED),
    };
    pi.draw(draw, [x + 75.0, y + 79.0]);
    si.draw(draw, [x + 93.0, y + 79.0]);
    ri.draw(draw, [x + 111.0, y + 79.0]);
    let all: Vec<&IconButton> = [&b.play, &b.pause, &b.reset, &b.confirm, &b.settings, &b.skip_missing, &b.skip_be].into_iter().chain(b.replace.iter()).collect();
    for button in &all {
        button.draw(draw, mouse, false);
    }
    let shift = host.modifiers().shift();
    let mut tip: Vec<Text> = Vec::new();
    if b.settings.hovered(mouse) {
        tip = b.settings.tooltip.clone();
    }
    if shown {
        let options: Vec<(&IconButton, &str)> = b
            .replace
            .iter()
            .zip(REPLACE_KEYS)
            .chain([(&b.skip_missing, "skipMissing"), (&b.skip_be, "skipBlockEntities")])
            .collect();
        for (button, key) in options {
            if !button.hovered(mouse) {
                continue;
            }
            tip = button.tooltip.clone();
            tip.push(hold_shift(shift));
            if shift {
                let (word, rgb) = if button.green { ("gui.schematicannon.optionEnabled", 0x00AA00) } else { ("gui.schematicannon.optionDisabled", 0xFF5555) };
                tip.push(ui::colored(ui::lang(word), rgb, false));
                tip.extend(cut(host, draw, &ui::lang(&format!("gui.schematicannon.option.{key}.description")), 0xAAAAAA, 200.0));
            }
        }
    }
    // The fuel bar.
    if ui::inside(mouse, [x + 36.0, y + 19.0, textures::SCHEMATICANNON_FUEL.w + 1.0, textures::SCHEMATICANNON_FUEL.h + 1.0]) {
        tip.clear();
        if d[data::FLAGS] & 1 != 0 {
            tip.push(Text::translate("create.gui.schematicannon.gunpowderLevel", vec![Text::literal("100")]));
            let name = Text::literal("(").append(Text::translate("block.create.creative_crate", Vec::new())).append(Text::literal(")"));
            tip.push(ui::colored(name, 0xAA00AA, false));
        } else {
            let per = super::entity::SHOTS_PER_GUNPOWDER;
            let shots = d[data::FUEL];
            let with = shots + d[data::GUNPOWDER] * per;
            let fill = (shots as f32 / per as f32 * 100.0) as i32;
            tip.push(Text::translate("create.gui.schematicannon.gunpowderLevel", vec![Text::literal(fill.to_string())]));
            let blue = |n: i32| ui::colored(Text::literal(n.to_string()), 0x5555FF, false);
            tip.push(ui::colored(Text::translate("create.gui.schematicannon.shotsRemaining", vec![blue(shots)]), 0xAAAAAA, false));
            if with != shots {
                tip.push(ui::colored(Text::translate("create.gui.schematicannon.shotsRemainingWithBackup", vec![blue(with)]), 0xAAAAAA, false));
            }
        }
    }
    // Empty slots' hints, the missing item, the list printer.
    let empty = |i: usize| match i {
        0 => !view().schematic,
        2 | 4 => true,
        _ => false,
    };
    for (i, at, key) in [(0usize, [15.0, 65.0], "schematic"), (2, [134.0, 19.0], "listPrinter"), (4, [15.0, 19.0], "gunpowder")] {
        if ui::inside(mouse, [x + at[0], y + at[1], 16.0, 16.0]) && empty(i) && !slot_filled(host, event.screen, i) {
            tip = cut(host, draw, &ui::lang(&format!("gui.schematicannon.slot.{key}")), 0xAAAAAA, 200.0);
        }
    }
    if let Some(stack) = view().missing.as_ref().and_then(|m| ItemStack::from_nbt(host, m))
        && ui::inside(mouse, [x + 128.0, y + 49.0, 17.0, 17.0])
    {
        let id = stack.item().id(host);
        tip = vec![Text::translate(super::requirement::description_id(host, &id), Vec::new())];
    }
    if ui::inside(mouse, [x + 112.0, y + 19.0, 17.0, 17.0]) {
        tip = vec![ui::lang("gui.schematicannon.listPrinter")];
    }
    ui::tooltip(draw, &tip, mouse);
}

/// Whether the menu's slot `i` holds something, as the screen shows it.
fn slot_filled(_host: &dyn ClientHost, _screen: &mod_api::ScreenView<'_>, i: usize) -> bool {
    let d = *DATA.lock().unwrap();
    match i {
        4 => d[data::GUNPOWDER] > 0,
        _ => false,
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> bool {
    if !open(event.screen) {
        return false;
    }
    let d = *DATA.lock().unwrap();
    let shown = *SETTINGS.lock().unwrap();
    let o = [event.screen.rect[0], event.screen.rect[1]];
    let m = event.screen.mouse;
    let b = buttons(o, &d, shown);
    let button = event.button;
    let Some(pos) = *CANNON.lock().unwrap() else { return false };
    let send = |option: super::entity::Opt, set: bool| {
        let i = super::entity::Opt::ALL.iter().position(|o| *o == option).unwrap_or(0) as i32;
        OUTBOX.lock().unwrap().push((pos, i, set));
        click(host);
    };
    use super::entity::Opt;
    if b.play.clicked(m, button) {
        send(Opt::Play, true);
        return true;
    }
    if b.pause.clicked(m, button) {
        send(Opt::Pause, true);
        return true;
    }
    if b.reset.clicked(m, button) {
        send(Opt::Stop, true);
        return true;
    }
    if b.settings.clicked(m, button) {
        *SETTINGS.lock().unwrap() = !shown;
        click(host);
        return true;
    }
    if b.confirm.clicked(m, button) {
        click(host);
        *CLOSE.lock().unwrap() = true;
        return true;
    }
    if shown {
        let mode = (d[data::FLAGS] >> 3) & 3;
        for (i, r) in b.replace.iter().enumerate() {
            if r.clicked(m, button) {
                if mode != i as i32 {
                    send(Opt::ALL[i], true);
                } else {
                    click(host);
                }
                return true;
            }
        }
        if b.skip_missing.clicked(m, button) {
            send(Opt::SkipMissing, d[data::FLAGS] & 2 == 0);
            return true;
        }
        if b.skip_be.clicked(m, button) {
            send(Opt::SkipBlockEntities, d[data::FLAGS] & 4 == 0);
            return true;
        }
    }
    false
}

/// The button click (`SoundEvents.UI_BUTTON_CLICK`).
fn click(host: &dyn ClientHost) {
    let play = mod_api::SoundPlay::ui("minecraft:ui.button.click");
    let _ = host.play_local_sound(&play, 0);
}
