//! The linked controller and lectern controller (`LinkedControllerItem`,
//! `LinkedControllerClientHandler`, `LinkedControllerServerHandler`, the input, bind and
//! stop-lectern packets, `LecternControllerBlock`, `LecternControllerBlockEntity`,
//! `LecternControllerRenderer`). Package R2 of the Create-95 plan owns this file.
//!
//! - A use in the air or on a block toggles the controller. While it is active the six movement
//!   controls (forward, back, left, right, jump, sneak) no longer move the player: their presses
//!   go to the server, which transmits on the frequency pair bound to each control from the
//!   player's position (`link::transmit`, 30 ticks, refreshed every 5 ticks while held). Escape,
//!   a screen, or the controller leaving the hands turns it off.
//! - A use on a redstone link starts bind mode: the next control pressed takes the link's two
//!   frequencies.
//! - A use on a bookless lectern puts the controller on it (`lectern_controller`). A player close
//!   enough uses it with a click; a sneaking click takes it back off (a lectern is left).
//!
//! The item keeps the frequencies in `create:linked_controller_items` as vanilla's container
//! contents (`[{slot, item}]`, control `i` in slots `2i` and `2i + 1`). The lectern keeps them
//! in `ControllerData`, its user in `User`.
//!
//! - A sneaking use (main hand) opens the frequency menu: [`super::controller_menu`].
//!
//! Not ported: the bind-mode outline around the link, and the controller's pressed-button model
//! (`LinkedControllerItemRenderer`).

use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockPart, ClientHost, Compound, Flow, Hand, Host, HostSide, InteractionResult, ItemStack, LevelRef, LivingRef,
    PayloadCodec, PayloadId, Registrar, RegistrationContext, ServerHost, SoundSource, Tag, Text, ToServer, VarInt,
};

use crate::kinetics::geometry::Dir;
use crate::redstone::link::{self, slots};
use crate::redstone::state;

pub const ITEM: &str = "create:linked_controller";
pub const ITEMS_COMPONENT: &str = "create:linked_controller_items";
pub const LECTERN: &str = "create:lectern_controller";
const LINK: &str = "create:redstone_link";
pub const CONTROLLER_DATA: &str = "ControllerData";
pub const USER: &str = "User";
const USING: &str = "IsUsingLecternController";
/// `ControlsUtil.getControls`.
const CONTROLS: [&str; 6] = ["key.forward", "key.back", "key.left", "key.right", "key.jump", "key.sneak"];
const PACKET_RATE: i32 = 5;

// --- The frequencies. ---

/// A container contents tag (`[{slot, item}]`) as (slot, stack tag) pairs.
fn contents(tag: Option<&Tag>) -> Vec<(i32, Compound)> {
    let Some(Tag::List(list)) = tag else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => match c.get(&"item".into()) {
                Some(Tag::Compound(item)) => Some((crate::kinetics::world::get_i32(c, "slot"), item.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn contents_tag(slots: &[(i32, Compound)]) -> Tag {
    Tag::List(
        slots
            .iter()
            .map(|(s, item)| {
                let mut c = Compound::new();
                c.insert("slot".into(), Tag::Int(*s));
                c.insert("item".into(), Tag::Compound(item.clone()));
                Tag::Compound(c)
            })
            .collect(),
    )
}

/// The controller's frequencies, from a stack.
fn stack_contents(stack: &ItemStack) -> Vec<(i32, Compound)> {
    let components = stack.components().map(|c| c.as_nbt().clone());
    contents(components.as_ref().and_then(|c| c.get(&ITEMS_COMPONENT.into())))
}

/// `toFrequency(controller, slot)`: control `button`'s network key (empty slots are the empty
/// frequency, as in Create).
fn key_for(slots: &[(i32, Compound)], button: i32) -> link::network::Key {
    let f = |s: i32| slots.iter().find(|e| e.0 == s).map_or_else(|| link::frequency_of(&Compound::new()), |e| link::frequency_of(&e.1));
    (f(button * 2), f(button * 2 + 1))
}

/// A player's UUID as the transmitter's owner.
fn owner(uuid: u128) -> u64 {
    (uuid >> 64) as u64 ^ uuid as u64
}

fn uuid_ints(uuid: u128) -> Tag {
    Tag::IntArray(vec![(uuid >> 96) as i32, (uuid >> 64) as i32, (uuid >> 32) as i32, uuid as i32])
}

fn uuid_of(tag: Option<&Tag>) -> Option<u128> {
    match tag {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(v.iter().fold(0u128, |a, &i| (a << 32) | u128::from(i as u32))),
        _ => None,
    }
}

fn is_controller(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| s.count() > 0 && s.item().id(host) == ITEM)
}

/// The controller in the main hand, else the off hand (`LinkedControllerPacketBase`).
fn held_controller(host: &dyn Host, living: LivingRef) -> Option<(Hand, ItemStack)> {
    [Hand::Main, Hand::Off].into_iter().find_map(|h| {
        let s = living.hand_item(host, h)?;
        is_controller(host, Some(&s)).then_some((h, s))
    })
}

// --- The packets. ---

/// `LinkedControllerInputPacket`: the controls (a bit each), pressed or released, and the
/// lectern used, if one is.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Input {
    pub buttons: VarInt,
    pub press: bool,
    pub lectern: bool,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}

/// `LinkedControllerBindPacket`: control `button` takes the link at x y z's frequencies.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Bind {
    pub button: VarInt,
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}

/// `LinkedControllerStopLecternPacket`.
#[derive(Debug, Clone, PayloadCodec)]
pub struct StopLectern {
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}

static SEND_INPUT: OnceLock<ToServer<Input>> = OnceLock::new();
static SEND_BIND: OnceLock<ToServer<Bind>> = OnceLock::new();
static SEND_STOP: OnceLock<ToServer<StopLectern>> = OnceLock::new();

fn block_pos(p: [f64; 3]) -> [i32; 3] {
    p.map(|v| v.floor() as i32)
}

/// `LinkedControllerInputPacket.handleItem/handleLectern` → `LinkedControllerServerHandler.receivePressed`.
fn receive_input(host: &mut dyn ServerHost, player: mod_api::PlayerRef, p: &Input) {
    if player.is_spectator(&*host) == Some(true) {
        return;
    }
    let Some(level) = player.level(&*host) else { return };
    let uuid = player.uuid();
    let slots = if p.lectern {
        let pos = [p.x.0, p.y.0, p.z.0];
        let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else { return };
        if uuid_of(data.get(&USER.into())) != Some(uuid) {
            return;
        }
        contents(data.get(&CONTROLLER_DATA.into()))
    } else {
        let Some((_, stack)) = held_controller(&*host, LivingRef::new(player.entity())) else { return };
        stack_contents(&stack)
    };
    let Some(at) = player.entity().position(&*host) else { return };
    let pos = block_pos(at);
    for b in 0..6 {
        if p.buttons.0 & (1 << b) != 0 {
            link::transmit(&*host, level, owner(uuid), pos, key_for(&slots, b), if p.press { 15 } else { 0 }, 30);
        }
    }
}

/// `LinkedControllerBindPacket.handleItem`: the link's two frequencies go into the control's slots.
fn receive_bind(host: &mut dyn ServerHost, player: mod_api::PlayerRef, p: &Bind) {
    if player.is_spectator(&*host) == Some(true) || !(0..6).contains(&p.button.0) {
        return;
    }
    let Some(level) = player.level(&*host) else { return };
    let living = LivingRef::new(player.entity());
    let Some((hand, stack)) = held_controller(&*host, living) else { return };
    let pos = [p.x.0, p.y.0, p.z.0];
    if level.block(&*host, pos).map(|b| b.id(&*host)).as_deref() != Some(LINK) {
        return;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(&*host)) else { return };
    let mut slots = stack_contents(&stack);
    for (i, key) in [link::FREQUENCY_FIRST, link::FREQUENCY_LAST].into_iter().enumerate() {
        let slot = p.button.0 * 2 + i as i32;
        slots.retain(|e| e.0 != slot);
        if let Some(Tag::Compound(f)) = data.get(&key.into())
            && !f.is_empty()
        {
            slots.push((slot, f.clone()));
        }
    }
    slots.sort_by_key(|e| e.0);
    let _ = living.set_hand_item(host, hand, Some(with_contents(&stack, &slots)));
}

fn with_contents(stack: &ItemStack, slots: &[(i32, Compound)]) -> ItemStack {
    let mut s = stack.clone();
    let mut patch = Compound::new();
    patch.insert(ITEMS_COMPONENT.into(), contents_tag(slots));
    let _ = s.apply_components(&patch);
    s
}

// --- The client (`LinkedControllerClientHandler`). ---

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Idle,
    Active,
    Bind,
}

struct Client {
    mode: Mode,
    lectern: Option<[i32; 3]>,
    selected: [i32; 3],
    cooldown: i32,
    pressed: u8,
    /// A lectern controller just clicked: it activates once the server names this player its user
    /// (`tryToggleActive`), within a second.
    pending_lectern: Option<([i32; 3], i32)>,
    /// Packets to send on the next tick (hooks with a read-only host queue them).
    outbox: Vec<Out>,
}

enum Out {
    Input(Input),
    Bind(Bind),
    Stop([i32; 3]),
}

static CLIENT: Mutex<Client> = Mutex::new(Client {
    mode: Mode::Idle,
    lectern: None,
    selected: [0; 3],
    cooldown: 0,
    pressed: 0,
    pending_lectern: None,
    outbox: Vec::new(),
});

fn input(buttons: u8, press: bool, lectern: Option<[i32; 3]>) -> Out {
    let p = lectern.unwrap_or([0; 3]);
    Out::Input(Input { buttons: VarInt(i32::from(buttons)), press, lectern: lectern.is_some(), x: VarInt(p[0]), y: VarInt(p[1]), z: VarInt(p[2]) })
}

impl Client {
    /// `onReset`.
    fn reset(&mut self) {
        self.cooldown = 0;
        self.selected = [0; 3];
        if let Some(l) = self.lectern.take() {
            self.outbox.push(Out::Stop(l));
        }
        if self.pressed != 0 {
            self.outbox.push(input(self.pressed, false, None));
        }
        self.pressed = 0;
    }

    fn toggle_bind(&mut self, pos: [i32; 3]) {
        if self.mode == Mode::Idle {
            self.mode = Mode::Bind;
            self.selected = pos;
        } else {
            self.mode = Mode::Idle;
            self.reset();
        }
    }

    fn toggle(&mut self) {
        if self.mode == Mode::Idle {
            self.mode = Mode::Active;
            self.lectern = None;
        } else {
            self.mode = Mode::Idle;
            self.reset();
        }
    }

    fn activate_in_lectern(&mut self, pos: [i32; 3]) {
        if self.mode == Mode::Idle {
            self.mode = Mode::Active;
            self.lectern = Some(pos);
        }
    }

    fn deactivate_in_lectern(&mut self) {
        if self.mode == Mode::Active && self.lectern.is_some() {
            self.mode = Mode::Idle;
            self.reset();
        }
    }
}

fn click_sound(host: &dyn ClientHost, pitch: f32) {
    let Some(player) = host.local_player() else { return };
    let Some(at) = player.entity().position(host) else { return };
    let corner = block_pos(at).map(|v| f64::from(v) + 0.5);
    let play = mod_api::SoundPlay::at("create:controller_click", SoundSource::Players, corner).with_volume(1.0).with_pitch(pitch);
    let _ = host.play_local_sound(&play, 0);
}

fn lectern_user(host: &dyn ClientHost, pos: [i32; 3]) -> Option<u128> {
    let level = host.level(host.dimension())?;
    if level.block(host, pos)?.id(host) != LECTERN {
        return None;
    }
    uuid_of(host.block_entity(level, pos)?.data(host)?.get(&USER.into()))
}

/// `LinkedControllerClientHandler.tick`.
fn client_tick(host: &mut dyn ClientHost) {
    let mut c = CLIENT.lock().unwrap();
    let me = host.local_player().map(|p| p.uuid());
    // `LecternControllerBlockEntity.tryToggleActive`.
    if let Some((pos, left)) = c.pending_lectern.take() {
        if me.is_some() && lectern_user(&*host, pos) == me {
            c.activate_in_lectern(pos);
        } else if left > 0 {
            c.pending_lectern = Some((pos, left - 1));
        }
    }
    if c.mode != Mode::Idle {
        tick_active(host, &mut c, me);
    }
    let out = std::mem::take(&mut c.outbox);
    drop(c);
    for o in out {
        match o {
            Out::Input(p) => {
                if let Some(t) = SEND_INPUT.get() {
                    let _ = t.send(host, &p);
                }
            }
            Out::Bind(p) => {
                if let Some(t) = SEND_BIND.get() {
                    let _ = t.send(host, &p);
                }
            }
            Out::Stop(p) => {
                if let Some(t) = SEND_STOP.get() {
                    let _ = t.send(host, &StopLectern { x: VarInt(p[0]), y: VarInt(p[1]), z: VarInt(p[2]) });
                }
            }
        }
    }
}

fn tick_active(host: &mut dyn ClientHost, c: &mut Client, me: Option<u128>) {
    if c.cooldown > 0 {
        c.cooldown -= 1;
    }
    let Some(player) = host.local_player() else { return };
    if player.is_spectator(&*host) == Some(true) {
        c.mode = Mode::Idle;
        c.reset();
        return;
    }
    if c.lectern.is_none() && held_controller(&*host, LivingRef::new(player.entity())).is_none() {
        c.mode = Mode::Idle;
        c.reset();
        return;
    }
    if let Some(l) = c.lectern
        && (me.is_none() || lectern_user(&*host, l) != me)
    {
        c.deactivate_in_lectern();
        return;
    }
    if host.current_screen().is_some() || host.is_key_down("key.keyboard.escape") {
        c.mode = Mode::Idle;
        c.reset();
        return;
    }
    let mut pressed = 0u8;
    let mut labels = Vec::new();
    for (i, name) in CONTROLS.iter().enumerate() {
        let m = host.mapping(name).ok().flatten();
        if m.as_ref().is_some_and(|m| m.down) {
            pressed |= 1 << i;
        }
        labels.push(m.map(|m| m.label));
    }
    let new = pressed & !c.pressed;
    let released = c.pressed & !pressed;
    if c.mode == Mode::Active {
        if released != 0 {
            c.outbox.push(input(released, false, c.lectern));
            click_sound(&*host, 0.5);
        }
        if new != 0 {
            c.outbox.push(input(new, true, c.lectern));
            c.cooldown = PACKET_RATE;
            click_sound(&*host, 0.75);
        }
        if c.cooldown == 0 && pressed != 0 {
            c.outbox.push(input(pressed, true, c.lectern));
            c.cooldown = PACKET_RATE;
        }
    }
    if c.mode == Mode::Bind
        && new != 0
    {
        let i = new.trailing_zeros() as usize;
        let level = host.level(host.dimension());
        let is_link = level.and_then(|l| l.block(&*host, c.selected)).is_some_and(|b| b.id(&*host) == LINK);
        if is_link {
            let s = c.selected;
            c.outbox.push(Out::Bind(Bind { button: VarInt(i as i32), x: VarInt(s[0]), y: VarInt(s[1]), z: VarInt(s[2]) }));
            let key = labels[i].clone().unwrap_or_else(|| Text::literal(CONTROLS[i]));
            let name = Text::literal(crate::ui::plain(&*host, &key));
            let _ = host.show_action_bar(Text::translate("create.linked_controller.key_bound", vec![name]));
        }
        c.mode = Mode::Idle;
    }
    c.pressed = pressed;
}

/// `controls.forEach(kb -> kb.setDown(false))`: the controls don't move the player while the
/// controller is on (or binding).
fn movement_input(event: &mut mod_api::MovementInputEvent) {
    if CLIENT.lock().unwrap().mode == Mode::Idle {
        return;
    }
    event.forward_key = false;
    event.backward_key = false;
    event.left_key = false;
    event.right_key = false;
    event.jump = false;
    event.sneak = false;
    event.sprint = false;
    event.forward = 0.0;
    event.strafe = 0.0;
}

/// `renderOverlay`: bind mode's prompt, a third across the screen above the hotbar.
fn gui_render(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden || CLIENT.lock().unwrap().mode != Mode::Bind {
        return;
    }
    let keys: Vec<Text> = CONTROLS
        .iter()
        .map(|n| host.mapping(n).ok().flatten().map_or_else(|| Text::literal(*n), |m| Text::literal(crate::ui::plain(host, &m.label))))
        .collect();
    let lines = vec![
        crate::ui::colored(crate::ui::lang("linked_controller.bind_mode"), 0xFFAA00, false),
        crate::ui::colored(Text::translate("create.linked_controller.press_keybind", keys), 0xAAAAAA, false),
    ];
    let [w, h] = event.batch.size();
    crate::ui::tooltip(&mut *event.batch, &lines, [w / 3.0 - 60.0, h - 60.0]);
}

// --- The lectern controller. ---

/// `playerInRange`: the eye within 0.4 of the block reach of the lectern's centre.
fn in_range(host: &dyn Host, entity: mod_api::EntityRef, pos: [i32; 3]) -> bool {
    let reach = 0.4 * LivingRef::new(entity).attribute_value(host, "minecraft:block_interaction_range").unwrap_or(4.5);
    let Some(eye) = entity.eye_position(host) else { return false };
    let d2: f64 = (0..3).map(|i| (eye[i] - (f64::from(pos[i]) + 0.5)).powi(2)).sum();
    d2 < reach * reach
}

fn is_using_lectern(host: &dyn Host, player: mod_api::PlayerRef) -> bool {
    player.persistent_data(host).is_some_and(|d| d.get(&USING.into()).is_some())
}

fn set_using(host: &mut dyn ServerHost, player: mod_api::PlayerRef, using: bool) {
    let mut d = player.persistent_data(&*host).unwrap_or_default();
    if using {
        d.insert(USING.into(), Tag::Byte(1));
    } else {
        d.remove(&USING.into());
    }
    let _ = player.set_persistent_data(host, d);
}

/// Lecterns whose user left this tick (`deactivatedThisTick`), and lecterns to send again.
static DEACTIVATED: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
static SYNC: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Controllers of removed lecterns to drop: (dimension unknown: the next level tick's), position,
/// facing, controller data.
static DROPS: Mutex<Vec<([i32; 3], Dir, Option<Tag>)>> = Mutex::new(Vec::new());

fn controller_stack(host: &dyn Host, data: Option<&Tag>) -> Option<ItemStack> {
    let key = host.item_key(&mod_api::Identifier::parse(ITEM).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    let slots = contents(data);
    Some(if slots.is_empty() { stack } else { with_contents(&stack, &slots) })
}

/// `dropController`'s item: above the lectern, a quarter towards its front.
fn drop_controller(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], facing: Dir, data: Option<&Tag>) {
    let Some(stack) = controller_stack(&*host, data) else { return };
    let n = facing.normal();
    let (x, y, z) = (f64::from(pos[0]) + 0.5 + 0.25 * f64::from(n[0]), f64::from(pos[1] + 1), f64::from(pos[2]) + 0.5 + 0.25 * f64::from(n[2]));
    let _ = level.spawn_item(host, x, y, z, stack, 10);
}

fn play(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str) {
    let at = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
}

fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Dir {
    level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North)
}

/// The lectern's state copied onto another block (`copyProperties`).
fn swapped_state(host: &dyn Host, level: LevelRef, pos: [i32; 3], to: &str) -> Option<mod_api::BlockState> {
    let p = |k: &str| level.block_property(host, pos, k).unwrap_or_else(|| "false".into());
    host.block_state_id(&format!("{to}[facing={},has_book={},powered={}]", p("facing"), p("has_book"), p("powered")))
}

/// `LecternControllerBlock.replaceLectern`: a bookless lectern takes the controller.
fn replace_lectern(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], controller: &ItemStack) {
    let Some(s) = swapped_state(&*host, level, pos, LECTERN) else { return };
    let _ = level.set_block(host, pos, s, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    if let Some(e) = host.block_entity(level, pos) {
        let mut d = Compound::new();
        d.insert(CONTROLLER_DATA.into(), contents_tag(&stack_contents(controller)));
        let _ = e.merge_data(host, d);
    }
    play(host, level, pos, "create:controller_put");
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `replaceWithLectern`: the lectern comes back; the removal drops the controller.
fn replace_with_lectern(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    play(host, level, pos, "create:controller_take");
    let Some(s) = swapped_state(&*host, level, pos, "minecraft:lectern") else { return };
    let _ = level.set_block(host, pos, s, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
}

/// `stopUsing`.
fn stop_using(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], data: &mut Compound, player: Option<mod_api::PlayerRef>) {
    data.remove(&USER.into());
    if let Some(p) = player {
        set_using(host, p, false);
    }
    DEACTIVATED.lock().unwrap().push((dim.to_owned(), pos));
    SYNC.lock().unwrap().push((dim.to_owned(), pos));
}

/// `tryStartUsing`.
fn try_start_using(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: mod_api::PlayerRef) {
    let dim = level.dimension_id().to_owned();
    if DEACTIVATED.lock().unwrap().contains(&(dim, pos)) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let data = entity.data(&*host).unwrap_or_default();
    if data.get(&USER.into()).is_some() || is_using_lectern(&*host, player) || !in_range(&*host, player.entity(), pos) {
        return;
    }
    let uuid = player.uuid();
    let mut d = Compound::new();
    d.insert(USER.into(), uuid_ints(uuid));
    let _ = entity.merge_data(host, d);
    set_using(host, player, true);
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

/// `swapControllers`: the held controller goes on the lectern; the lectern's goes to the hand
/// (emptied by the swap) — or drops when the hand still holds something.
fn swap_controllers(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: mod_api::PlayerRef, hand: Hand, stack: &ItemStack) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut data = entity.data(&*host).unwrap_or_default();
    let old = data.get(&CONTROLLER_DATA.into()).cloned();
    let living = LivingRef::new(player.entity());
    if stack.count() <= 1 {
        if let Some(s) = controller_stack(&*host, old.as_ref()) {
            let _ = living.set_hand_item(host, hand, Some(s));
        }
    } else {
        let mut rest = stack.clone();
        let _ = rest.set_count(stack.count() - 1);
        let _ = living.set_hand_item(host, hand, Some(rest));
        let facing = facing_at(&*host, level, pos);
        if let Some(u) = uuid_of(data.get(&USER.into()))
            && let Some(p) = host.player(u)
        {
            stop_using(host, level.dimension_id(), pos, &mut data, Some(p));
        }
        drop_controller(host, level, pos, facing, old.as_ref());
    }
    data.insert(CONTROLLER_DATA.into(), contents_tag(&stack_contents(stack)));
    let _ = entity.replace_data(host, data);
    play(host, level, pos, "create:controller_put");
    crate::features::shared().kinetics.sync(level.dimension_id(), pos);
}

struct LecternPart;

#[mod_api::horizon_part]
impl BlockPart for LecternPart {
    fn has_analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `getAnalogOutputSignal`: 15.
    fn analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        event.output = 15;
    }
}

struct LecternEntity;

#[mod_api::horizon_part]
impl BlockPart for LecternEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for LecternEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// `tick` (server): the user stops once gone, out of reach or no longer using it.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        let dim = level.dimension_id().to_owned();
        let pos = event.pos;
        DEACTIVATED.lock().unwrap().retain(|e| *e != (dim.clone(), pos));
        let nbt = &mut event.entity.nbt;
        let Some(uuid) = uuid_of(nbt.get(&USER.into())) else {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
            return;
        };
        let player = host.player(uuid).filter(|p| p.level(&*host).is_some_and(|l| l.dimension_id() == dim));
        match player {
            None => stop_using(host, &dim, pos, nbt, None),
            Some(p) => {
                if !in_range(&*host, p.entity(), pos) || !is_using_lectern(&*host, p) {
                    stop_using(host, &dim, pos, nbt, Some(p));
                } else {
                    *event.reply = mod_api::BlockEntityTickReply::Unchanged;
                }
            }
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [CONTROLLER_DATA, USER] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `onRemove` → `dropController`.
    fn pre_remove_side_effects(&self, _level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let facing = Dir::parse(&state::lprop(&*_level, event.state, "facing").unwrap_or_default()).unwrap_or(Dir::North);
        DROPS.lock().unwrap().push(([event.pos.x, event.pos.y, event.pos.z], facing, event.entity.nbt.get(&CONTROLLER_DATA.into()).cloned()));
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw(host, event);
    }
}

/// `LecternControllerRenderer`: the controller lies on the lectern's slope.
fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let facing = state::prop(host, event.state, "facing").and_then(|f| Dir::parse(&f)).unwrap_or(Dir::North);
    let Some(stack) = controller_stack(host, None) else { return };
    let draw = &mut *event.draw;
    draw.push();
    draw.translate([0.5, 1.45, 0.5]);
    draw.rotate_about([0.0, 1.0, 0.0], slots::horizontal_angle(facing) - 90.0, [0.0, 0.0, 0.0]);
    draw.translate([0.28, 0.0, 0.0]);
    draw.rotate_about([0.0, 0.0, 1.0], -22.0, [0.0, 0.0, 0.0]);
    let _ = draw.item(&stack, mod_api::ItemDisplayContext::None, None, 0);
    draw.pop();
}

// --- Uses. ---

/// `LinkedControllerItem.onItemUseFirst` and `LecternControllerBlock.useItemOn` (server).
fn use_on_block_server(host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    let click = event.click;
    let level = host.level(click.dimension.key().id())?;
    let block = level.block(&*host, click.pos)?.id(&*host);
    let player = host.player(click.player)?;
    let sneaking = crate::wrench::sneaking(&*host, click.player_entity_id);
    let controller = is_controller(&*host, click.stack);
    let may_build = player.may_build(&*host) != Some(false);
    match event.phase {
        mod_api::UsePhase::ItemBeforeBlock if controller && may_build => {
            if sneaking {
                if block == LECTERN {
                    let stack = click.stack?.clone();
                    swap_controllers(host, level, click.pos, player, click.hand, &stack);
                    return Some(InteractionResult::Success);
                }
                return None;
            }
            if block == LINK {
                let _ = player.set_item_cooldown(host, ITEM, 2);
                return Some(InteractionResult::Success);
            }
            if block == "minecraft:lectern" && level.block_property(&*host, click.pos, "has_book").as_deref() == Some("false") {
                let stack = click.stack?.clone();
                let mut one = stack.clone();
                let _ = one.set_count(1);
                if player.is_creative(&*host) != Some(true) {
                    let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, stack.shrink(1));
                }
                replace_lectern(host, level, click.pos, &one);
                return Some(InteractionResult::Success);
            }
            None
        }
        mod_api::UsePhase::Block if block == LECTERN => {
            if !sneaking && in_range(&*host, player.entity(), click.pos) {
                try_start_using(host, level, click.pos, player);
                return Some(InteractionResult::Success);
            }
            if sneaking && click.stack.is_none_or(|s| s.count() == 0) {
                replace_with_lectern(host, level, click.pos);
                return Some(InteractionResult::Success);
            }
            None
        }
        _ => None,
    }
}

/// The client's side of the same clicks.
fn use_on_block_client(host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
    let click = event.click;
    let level = host.level(click.dimension.key().id())?;
    let block = level.block(host, click.pos)?.id(host);
    let player = host.local_player()?;
    let sneaking = crate::wrench::sneaking(host, click.player_entity_id);
    let controller = is_controller(host, click.stack);
    let may_build = player.may_build(host) != Some(false);
    match event.phase {
        mod_api::UsePhase::ItemBeforeBlock if controller && may_build => {
            if sneaking {
                return (block == LECTERN).then_some(InteractionResult::Success);
            }
            if block == LINK {
                CLIENT.lock().unwrap().toggle_bind(click.pos);
                return Some(InteractionResult::Success);
            }
            (block == "minecraft:lectern" && level.block_property(host, click.pos, "has_book").as_deref() == Some("false"))
                .then_some(InteractionResult::Success)
        }
        mod_api::UsePhase::Block if block == LECTERN => {
            if !sneaking && in_range(host, player.entity(), click.pos) {
                CLIENT.lock().unwrap().pending_lectern = Some((click.pos, 20));
                return Some(InteractionResult::Success);
            }
            (sneaking && click.stack.is_none_or(|s| s.count() == 0)).then_some(InteractionResult::Success)
        }
        _ => None,
    }
}

/// `LinkedControllerItem.use`: toggles the controller; a sneaking main hand opens the menu (not
/// ported: it does nothing more).
fn use_item(host: HostSide<'_>, hand: Hand, player_entity_id: i32) -> Option<InteractionResult> {
    match host {
        HostSide::Client(h) => {
            let sneaking = crate::wrench::sneaking(&*h, player_entity_id);
            if !sneaking {
                CLIENT.lock().unwrap().toggle();
            } else if hand == Hand::Main {
                // A sneaking use opens the frequency menu (`openMenu`).
                super::controller_menu::request_open();
            }
            Some(InteractionResult::Success)
        }
        HostSide::Server(h) => {
            if !crate::wrench::sneaking(&*h, player_entity_id)
                && let Some(p) = h.players().acting_player()
            {
                let _ = p.set_item_cooldown(h, ITEM, 2);
            }
            Some(InteractionResult::Success)
        }
    }
}

struct ControllerItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for ControllerItem {
    fn use_item(&self, host: HostSide<'_>, event: &mut mod_api::UseItemEvent<'_>) -> Option<InteractionResult> {
        use_item(host, event.hand, event.player_entity_id)
    }

    /// On a block too: Create's `useOn` passes and the client then uses the item in the air.
    fn use_on(&self, host: HostSide<'_>, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        use_item(host, event.hand, event.player_entity_id)
    }
}

// --- The feature. ---

fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let syncs: Vec<[i32; 3]> = {
        let mut v = SYNC.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = v.drain(..).partition(|e| e.0 == dim);
        *v = rest;
        mine.into_iter().map(|e| e.1).collect()
    };
    for pos in syncs {
        crate::features::shared().kinetics.sync(&dim, pos);
    }
    let drops = std::mem::take(&mut *DROPS.lock().unwrap());
    for (pos, facing, data) in drops {
        drop_controller(host, level, pos, facing, data.as_ref());
    }
}

pub struct Controller;

pub static FEATURE: Controller = Controller;

impl crate::features::Feature for Controller {
    fn name(&self) -> &'static str {
        "redstone::logic::controller"
    }

    fn component_types(&self, types: &mut Vec<String>) {
        types.push(ITEMS_COMPONENT.into());
    }

    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let item = registrar.item_key(ITEM);
        registrar.item_part(item, ControllerItem);
        let key = registrar.block_key(LECTERN);
        registrar.block_part(key, LecternPart);
        let ty = registrar.block_entity_type("lectern_controller").blocks(&["lectern_controller"]).build();
        let attached = registrar.block_entity_part(&ty, LecternEntity);
        debug_assert!(attached.is_ok(), "lectern_controller: {attached:?}");
        let mut payloads = registrar.payload_handlers();
        let mut view = payloads.registrar("1");
        let t = view.play_to_server_typed::<Input>(PayloadId("create:controller_input".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            receive_input(host, player, &p);
            Ok(())
        });
        let _ = SEND_INPUT.set(t);
        let t = view.play_to_server_typed::<Bind>(PayloadId("create:controller_bind".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            receive_bind(host, player, &p);
            Ok(())
        });
        let _ = SEND_BIND.set(t);
        let t = view.play_to_server_typed::<StopLectern>(PayloadId("create:controller_stop_lectern".into()), |p, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            let pos = [p.x.0, p.y.0, p.z.0];
            // `tryStopUsing`.
            if let Some(level) = player.level(&*host)
                && let Some(e) = host.block_entity(level, pos)
                && let Some(mut data) = e.data(&*host)
                && uuid_of(data.get(&USER.into())) == Some(player.uuid())
                && data.get(&USER.into()).is_some()
            {
                stop_using(host, level.dimension_id(), pos, &mut data, Some(player));
                let _ = e.replace_data(host, data);
            }
            Ok(())
        });
        let _ = SEND_STOP.set(t);
        super::controller_menu::register(registrar);
    }

    fn level_tick(&self, host: &mut dyn ServerHost, level: LevelRef) {
        level_tick(host, level);
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Server(h) = host else {
            return Flow::Continue;
        };
        match use_on_block_server(h, event) {
            Some(r) => {
                *event.cancellation_result = r;
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }

    fn client_use(&self, host: &dyn ClientHost, event: &mod_api::UseItemOnBlockEvent<'_>) -> Option<InteractionResult> {
        use_on_block_client(host, event)
    }

    fn client_tick(&self, host: &mut dyn ClientHost) {
        client_tick(host);
        super::controller_menu::client_tick(host);
    }

    fn screen_render(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        super::controller_menu::render(host, event);
    }

    fn screen_mouse_pressed(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some("create")
            && super::controller_menu::is_open()
            && super::controller_menu::clicked(host, event.button as i32, event.screen.mouse, host.modifiers().shift())
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn movement_input(&self, _host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        movement_input(event);
    }

    fn gui_render(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        gui_render(host, event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_round_trip() {
        let u = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210u128;
        assert_eq!(uuid_of(Some(&uuid_ints(u))), Some(u));
    }

    /// Control 2 (left) reads slots 4 and 5; an unbound slot is the empty frequency.
    #[test]
    fn buttons_read_their_slot_pair() {
        let stack = |id: &str| {
            let mut c = Compound::new();
            c.insert("id".into(), Tag::String(id.into()));
            c
        };
        let slots = vec![(4, stack("minecraft:stone")), (5, stack("minecraft:dirt")), (6, stack("minecraft:sand"))];
        let (a, b) = key_for(&slots, 2);
        assert_eq!(a.item, "minecraft:stone");
        assert_eq!(b.item, "minecraft:dirt");
        let (c, d) = key_for(&slots, 3);
        assert_eq!(c.item, "minecraft:sand");
        assert_eq!(d, link::frequency_of(&Compound::new()));
    }
}
