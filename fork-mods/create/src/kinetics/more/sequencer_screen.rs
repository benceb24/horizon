//! `SequencedGearshiftScreen`: a use on the gearshift opens it on the client (`useItemOn`), with
//! the instructions the server synced; each row has a type, a value and a speed input changed by
//! the mouse wheel. Closing it sends the list (`ConfigureSequencedGearshiftPacket`), which the
//! server applies with `run(-1)` (`sequencer::configure`).

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, DrawContext, Host, HostSide, InteractionResult, PayloadCodec, PayloadId, Registrar,
    ServerHost, Text, ToServer, UsePhase, VarInt,
};

use super::sequencer::{self as seq, Instruction, Kind, MODIFIERS};
use crate::ui::{self, IconButton, ScrollInput, icons, textures};

/// The configuration a closed screen sends.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Configure {
    pub dimension: String,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    /// `TYPE,MODIFIER,VALUE` per instruction, joined by `;`.
    pub list: String,
}

static SEND: OnceLock<ToServer<Configure>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Configure>(PayloadId("create:configure_sequencer".into()), |p, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive(host, player, &p);
        Ok(())
    });
    let _ = SEND.set(token);
}

fn encode(list: &[Instruction]) -> String {
    list.iter()
        .map(|i| format!("{},{},{}", i.kind.name(), i.modifier, i.value))
        .collect::<Vec<_>>()
        .join(";")
}

fn decode(s: &str) -> Vec<Instruction> {
    s.split(';')
        .filter_map(|part| {
            let mut it = part.split(',');
            let kind = Kind::parse(it.next()?);
            let modifier: i8 = it.next()?.parse().ok()?;
            let value: i32 = it.next()?.parse().ok()?;
            MODIFIERS.iter().any(|(m, _)| *m == modifier).then_some(Instruction { kind, modifier, value })
        })
        .collect()
}

fn receive(host: &mut dyn ServerHost, player: mod_api::PlayerRef, p: &Configure) {
    let pos = [p.x.0, p.y.0, p.z.0];
    let Some(level) = host.level(&p.dimension) else { return };
    // `BlockEntityConfigurationPacket`: only from a player near the block.
    let Some(at) = player.entity().position(&*host) else { return };
    let d2: f64 = (0..3).map(|i| (pos[i] as f64 + 0.5 - at[i]).powi(2)).sum();
    if d2 > 20.0 * 20.0 {
        return;
    }
    seq::configure(host, level, pos, decode(&p.list));
}

struct Ui {
    dimension: String,
    pos: [i32; 3],
    list: Vec<Instruction>,
    /// The three inputs of each row: type, value, speed.
    rows: Vec<[ScrollInput; 3]>,
    confirm: IconButton,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
static OPEN: Mutex<Option<(String, [i32; 3])>> = Mutex::new(None);
static CLOSE: Mutex<bool> = Mutex::new(false);
static PENDING: Mutex<Vec<Configure>> = Mutex::new(Vec::new());

const W: f32 = 173.0;
const H: f32 = 161.0;
const ROW: f32 = 22.0;

/// `AbstractSimiScreen`: centred, moved 20 left (`setWindowOffset(-20, 0)`).
fn origin(size: [f32; 2]) -> [f32; 2] {
    [((size[0] - W) / 2.0).floor() - 20.0, ((size[1] - H) / 2.0).floor()]
}

fn kind_options() -> Vec<Text> {
    Kind::ALL
        .iter()
        .map(|k| ui::lang(&format!("gui.sequenced_gearshift.instruction.{}.descriptive", k.name().to_lowercase())))
        .collect()
}

fn speed_options() -> Vec<Text> {
    MODIFIERS
        .iter()
        .map(|(_, n)| ui::lang(&format!("gui.sequenced_gearshift.speed.{}", n.to_lowercase())))
        .collect()
}

fn parameter_key(k: Kind) -> &'static str {
    match k {
        Kind::TurnAngle => "angle",
        Kind::TurnDistance => "distance",
        Kind::Delay => "duration",
        _ => "",
    }
}

/// `initInputsOfRow` and `updateParamsOfRow`.
fn inputs(o: [f32; 2], row: usize, i: &Instruction) -> [ScrollInput; 3] {
    let x = o[0] + 30.0;
    let y = o[1] + 20.0 + ROW * row as f32;
    let mut kind = ScrollInput::selection([x, y, 50.0, 18.0], kind_options())
        .titled(ui::lang("gui.sequenced_gearshift.instruction"));
    kind.set_state(i.kind.ordinal() as i32);
    let mut value = ScrollInput::new([x + 58.0, y, 28.0, 18.0]);
    if i.kind.has_value() {
        value = value.with_range(1, i.kind.max_value() + 1).titled(ui::lang(&format!(
            "gui.sequenced_gearshift.instruction.{}.{}",
            i.kind.name().to_lowercase(),
            parameter_key(i.kind)
        )));
        value.shift_step = i.kind.shift_step();
        value.set_state(i.value);
    }
    let mut speed = ScrollInput::selection([x + 88.0, y, 28.0, 18.0], speed_options())
        .titled(ui::lang("gui.sequenced_gearshift.speed"));
    speed.set_state(MODIFIERS.iter().position(|(m, _)| *m == i.modifier).unwrap_or(1) as i32);
    [kind, value, speed]
}

fn rebuild(ui: &mut Ui, o: [f32; 2]) {
    ui.rows = ui.list.iter().enumerate().map(|(r, i)| inputs(o, r, i)).collect();
    ui.confirm = IconButton::new([o[0] + W - 33.0, o[1] + H - 24.0], icons::I_CONFIRM);
}

/// `SequencedGearshiftBlock.useItemOn`: not with a wrench, nor with a kinetic block item aimed
/// at a shaft face (it is placed); otherwise the client opens the screen. Both sides answer.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> mod_api::Flow {
    if event.phase != UsePhase::Block {
        return mod_api::Flow::Continue;
    }
    let h: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let click = event.click;
    let Some(level) = h.level(click.dimension.key().id()) else { return mod_api::Flow::Continue };
    if level.block(h, click.pos).is_none_or(|b| b.id(h) != "create:sequenced_gearshift") {
        return mod_api::Flow::Continue;
    }
    let held = click.stack.filter(|s| s.count() > 0).map(|s| s.item().id(h));
    if held.as_deref() == Some("create:wrench") {
        return mod_api::Flow::Continue;
    }
    let face = crate::kinetics::geometry::Dir::from_offset(click.hit.face);
    let kinetic_item = held
        .as_deref()
        .and_then(|id| id.strip_prefix("create:"))
        .is_some_and(|p| crate::kinetics::kinds::all_kinetic_blocks().contains(&p) || p == "vertical_gearbox");
    if kinetic_item
        && let Some(face) = face
        && seq::has_shaft(&|k| level.block_property(h, click.pos, k), face)
    {
        return mod_api::Flow::Continue;
    }
    if matches!(host, HostSide::Client(_)) && click.hand == mod_api::Hand::Main {
        *OPEN.lock().unwrap() = Some((click.dimension.key().id().to_owned(), click.pos));
    }
    *event.cancellation_result = InteractionResult::Success;
    mod_api::Flow::Cancel
}

/// Opens a requested screen; sends the list of a screen that closed.
pub fn client_tick(host: &mut dyn ClientHost) {
    if let Some((dimension, pos)) = OPEN.lock().unwrap().take()
        && let Some(level) = host.level(&dimension)
    {
        let data: Compound = host.block_entity(level, pos).and_then(|e| e.data(&*host)).unwrap_or_default();
        if host.mod_screen_open("create") {
            let mut ui = Ui {
                dimension,
                pos,
                list: seq::instructions(&data),
                rows: Vec::new(),
                confirm: IconButton::new([0.0, 0.0], icons::I_CONFIRM),
            };
            rebuild(&mut ui, [0.0, 0.0]);
            *UI.lock().unwrap() = Some(ui);
        }
    }
    let close = std::mem::take(&mut *CLOSE.lock().unwrap());
    let mut guard = UI.lock().unwrap();
    if guard.is_some() && (close || host.mod_screen() != Some("create")) {
        // `removed`: the list goes to the server.
        let ui = guard.take().unwrap();
        PENDING.lock().unwrap().push(Configure {
            dimension: ui.dimension,
            x: VarInt(ui.pos[0]),
            y: VarInt(ui.pos[1]),
            z: VarInt(ui.pos[2]),
            list: encode(&ui.list),
        });
        drop(guard);
        if close {
            host.mod_screen_close("create");
        }
    } else {
        drop(guard);
    }
    let pending = std::mem::take(&mut *PENDING.lock().unwrap());
    if let Some(token) = SEND.get() {
        for p in &pending {
            let _ = token.send(host, p);
        }
    }
}

pub fn is_open() -> bool {
    UI.lock().unwrap().is_some()
}

fn label(draw: &mut dyn DrawContext, o: [f32; 2], x: f32, y: f32, text: &str) {
    // `label`: at (x, 26 + y), `0xFFFFEE` with a shadow.
    draw.text(text, [o[0] + x, o[1] + 26.0 + y], 0xFFFF_FFEE, true);
}

/// `SequencerInstructions.formatValue`.
fn format_value(host: &dyn ClientHost, k: Kind, v: i32) -> String {
    match k {
        Kind::TurnAngle => format!("{v}{}", ui::plain(host, &ui::lang("generic.unit.degrees"))),
        Kind::TurnDistance => format!("{v}m"),
        Kind::Delay if v >= 20 => format!("{}s", v / 20),
        Kind::Delay => format!("{v}t"),
        _ => v.to_string(),
    }
}

/// `InstructionSpeedModifiers.label`.
fn speed_label(m: i8) -> &'static str {
    match m {
        2 => ">>",
        1 => "->",
        -1 => "<-",
        _ => "<<",
    }
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return };
    if host.mod_screen() != Some("create") {
        return;
    }
    let draw = &mut *event.draw;
    let mouse = event.screen.mouse;
    let size = draw.size();
    let o = origin(size);
    if ui.confirm.at != [o[0] + W - 33.0, o[1] + H - 24.0] {
        rebuild(ui, o);
    }
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    textures::SEQUENCER.draw(draw, o);
    for row in 0..5 {
        let y = o[1] + 16.0 + ROW * row as f32;
        let Some(i) = ui.list.get(row) else {
            textures::SEQUENCER_EMPTY.draw(draw, [o[0], y]);
            continue;
        };
        let bg = match i.kind {
            Kind::TurnAngle | Kind::TurnDistance => textures::SEQUENCER_INSTRUCTION,
            Kind::Delay => textures::SEQUENCER_DELAY,
            Kind::Await => textures::SEQUENCER_AWAIT,
            Kind::End => textures::SEQUENCER_END,
        };
        bg.draw(draw, [o[0], y]);
        let y_off = ROW * row as f32;
        let name = ui::plain(
            host,
            &ui::lang(&format!("gui.sequenced_gearshift.instruction.{}", i.kind.name().to_lowercase())),
        );
        label(draw, o, 36.0, y_off - 1.0, &name);
        if i.kind.has_value() {
            let text = format_value(host, i.kind, i.value);
            let w = draw.text_width(&text);
            label(draw, o, 90.0 + (12.0 - (w / 2.0).floor()), y_off - 1.0, &text);
        }
        if i.kind.has_speed() {
            label(draw, o, 127.0, y_off - 1.0, speed_label(i.modifier));
        }
    }
    let title = ui::plain(host, &ui::lang("gui.sequenced_gearshift.title"));
    let tw = draw.text_width(&title);
    draw.text(&title, [o[0] + ((W - 8.0) / 2.0).floor() - (tw / 2.0).floor(), o[1] + 4.0], 0xFF59_2424, false);
    ui.confirm.draw(draw, mouse, false);
    // The hovered input's tooltip.
    for (r, row) in ui.rows.iter().enumerate() {
        let Some(i) = ui.list.get(r) else { continue };
        for (n, input) in row.iter().enumerate() {
            let shown = n == 0 || (n == 1 && i.kind.has_value()) || (n == 2 && i.kind.has_speed());
            if shown && input.hovered(mouse) {
                ui::tooltip(draw, &input.tooltip(), mouse);
            }
        }
    }
}

/// A click: the confirm button closes the screen.
pub fn clicked(button: i32, mouse: [f32; 2]) -> bool {
    let guard = UI.lock().unwrap();
    let Some(ui) = guard.as_ref() else { return false };
    if ui.confirm.clicked(mouse, button) {
        *CLOSE.lock().unwrap() = true;
    }
    true
}

/// `instructionUpdated`: a new type takes its default value; END drops the rows after it, and a
/// last row that isn't END gets an END after it (up to five).
fn set_kind(list: &mut Vec<Instruction>, row: usize, kind: Kind) {
    list[row].kind = kind;
    list[row].value = kind.default_value();
    if kind == Kind::End {
        list.truncate(row + 1);
    } else if row + 1 < 5 && row + 1 == list.len() {
        list.push(Instruction::new(Kind::End, 1));
    }
}

/// The value input's step (`standardStep`, or the delay's `withStepFunction`).
fn value_step(kind: Kind, current: i32, forward: bool, shift: bool) -> i32 {
    if kind == Kind::Delay {
        let v = if forward { current } else { current - 1 };
        return if v < 20 {
            if shift { 20 } else { 1 }
        } else if shift {
            100
        } else {
            20
        };
    }
    if shift { kind.shift_step() } else { 1 }
}

pub fn scrolled(host: &dyn ClientHost, mouse: [f32; 2], delta: f32, shift: bool) -> bool {
    let mut guard = UI.lock().unwrap();
    let Some(ui) = guard.as_mut() else { return false };
    if delta == 0.0 {
        return true;
    }
    for r in 0..ui.rows.len().min(ui.list.len()) {
        let i = ui.list[r];
        if ui.rows[r][0].scrolled(host, mouse, delta, false) {
            let kind = Kind::ALL[ui.rows[r][0].state as usize];
            set_kind(&mut ui.list, r, kind);
            let o = [ui.confirm.at[0] + 33.0 - W, ui.confirm.at[1] + 24.0 - H];
            rebuild(ui, o);
            return true;
        }
        if i.kind.has_value() && ui.rows[r][1].hovered(mouse) {
            let forward = delta > 0.0;
            let step = value_step(i.kind, i.value, forward, shift);
            let mut v = i.value + if forward { step } else { -step };
            if shift && i.kind != Kind::Delay && step != 0 {
                v -= v % step;
            }
            let v = v.clamp(1, i.kind.max_value());
            if v != i.value {
                ui.list[r].value = v;
                ui.rows[r][1].set_state(v);
                let span = i.kind.max_value().max(1) as f32;
                crate::fx::play_ui(host, crate::fx::sounds::SCROLL_VALUE, 1.5 + 0.1 * (v - 1) as f32 / span);
            }
            return true;
        }
        if i.kind.has_speed() && ui.rows[r][2].scrolled(host, mouse, delta, false) {
            ui.list[r].modifier = MODIFIERS[ui.rows[r][2].state as usize].0;
            return true;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_survives_the_payload() {
        let list = vec![
            Instruction { kind: Kind::TurnAngle, modifier: -2, value: 45 },
            Instruction { kind: Kind::Delay, modifier: 1, value: 40 },
            Instruction::new(Kind::End, 1),
        ];
        assert_eq!(decode(&encode(&list)), list);
    }

    #[test]
    fn choosing_end_drops_the_rows_after_it() {
        let mut list = vec![Instruction::new(Kind::TurnAngle, 90), Instruction::new(Kind::Delay, 10), Instruction::new(Kind::End, 1)];
        set_kind(&mut list, 0, Kind::End);
        assert_eq!(list.len(), 1);
        set_kind(&mut list, 0, Kind::Delay);
        assert_eq!(list, vec![Instruction::new(Kind::Delay, 10), Instruction::new(Kind::End, 1)]);
    }
}
