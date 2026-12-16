//! Minecart couplings (`MinecartCouplingItem`, `CouplingHandler`, `CouplingPhysics`,
//! `CouplingRenderer`, the coupling half of `MinecartController`).
//!
//! A coupling used on a cart picks it; used on a second cart it joins the two at the distance
//! between them (whole blocks, at least 2, at most `maxCartCouplingLength` 32), taking one coupling
//! unless the player is in creative. A cart holds at most two couplings and a chain never closes
//! into a loop. Each tick the pair is pulled back to that distance: their motions bend towards it
//! (`softCollisionStep`, along their rails) and, past an eighth of a block, the carts are moved
//! along their rails to it (`hardCollisionStep`). A cart a contraption holds still (its drill
//! breaking a block) holds the cart coupled to it still too (`MinecartController`'s internal
//! stall). A wrench on a coupled cart takes its couplings off and gives them back; a cart that is
//! gone (broken, burnt) drops its couplings where it was.
//!
//! The couplings are world data (`couplings.dat`: the carts' UUIDs, the length, where the carts
//! last were, a held cart's motion) and are sent to the level's players for drawing (by entity id).
//!
//! A cart assembler makes a coupling of its own between two carts carrying one contraption
//! (`tryToCoupleCarts` with no player, `CouplingData.contraption`): the cart the contraption rides
//! leads. It costs no item and gives none back; taking it off (a wrench, a cart gone) puts the
//! contraption down (`MinecartController.removeConnection`; `contraptions::cart` sees it gone).

use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, Compound, EntityRef, EntityUuid, HostSide, InteractionResult, ItemStack, LevelRef, LightCoords,
    ModelInstance, Overlay, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Tag, Text, ToClient,
};

use crate::kinetics::geometry::Dir;
use crate::saved::{Saved, SavedData};

pub const ITEM: &str = "create:minecart_coupling";
/// `maxCartCouplingLength`.
const MAX_LENGTH: i32 = 32;
const MAX_RESOLVE_SPEED: f64 = 1.75;

pub const PARTS: [crate::features::Part; 3] = [
    ("coupling_attachment", "create:entity/minecart_coupling/attachment", Dir::North),
    ("coupling_ring", "create:entity/minecart_coupling/ring", Dir::North),
    ("coupling_connector", "create:entity/minecart_coupling/connector", Dir::North),
];

// --- World data. ---

#[derive(Clone, Debug, PartialEq)]
struct Link {
    dimension: String,
    /// The leading cart and the cart it pulls (`mainCartID`, `connectedCartID`).
    carts: [u128; 2],
    length: f32,
    /// Where each cart last was.
    last: [[f64; 3]; 2],
    /// A cart held still for the other (its motion, given back when let go).
    held: [Option<[f64; 3]>; 2],
    /// Made by a cart assembler for a contraption on both carts (`CouplingData.contraption`).
    contraption: bool,
}

#[derive(Default)]
struct Couplings {
    links: Vec<Link>,
}

fn uuid_tag(uuid: u128) -> Tag {
    Tag::IntArray(vec![(uuid >> 96) as i32, (uuid >> 64) as i32, (uuid >> 32) as i32, uuid as i32].into())
}

fn uuid_of(tag: Option<&Tag>) -> Option<u128> {
    match tag {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(v.iter().fold(0u128, |acc, &x| (acc << 32) | x as u32 as u128)),
        _ => None,
    }
}

fn vec_tag(v: [f64; 3]) -> Tag {
    Tag::List(v.iter().map(|d| Tag::Double(d.to_bits())).collect::<Vec<_>>().into())
}

fn vec_of(tag: Option<&Tag>) -> Option<[f64; 3]> {
    match tag {
        Some(Tag::List(l)) if l.len() == 3 => {
            let v: Vec<f64> = l
                .iter()
                .map(|t| if let Tag::Double(d) = t { f64::from_bits(*d) } else { 0.0 })
                .collect();
            Some([v[0], v[1], v[2]])
        }
        _ => None,
    }
}

impl SavedData for Couplings {
    const FILE: &'static str = "couplings.dat";

    fn load(nbt: &Compound) -> Self {
        let mut links = Vec::new();
        if let Some(Tag::List(list)) = nbt.get(&"Couplings".into()) {
            for t in list.iter() {
                let Tag::Compound(c) = t else { continue };
                let (Some(a), Some(b)) = (uuid_of(c.get(&"Main".into())), uuid_of(c.get(&"Connected".into()))) else {
                    continue;
                };
                let dimension = match c.get(&"Dimension".into()) {
                    Some(Tag::String(s)) => s.to_string_lossy(),
                    _ => "minecraft:overworld".to_owned(),
                };
                links.push(Link {
                    dimension,
                    carts: [a, b],
                    length: crate::kinetics::world::get_f32(c, "Length").max(2.0),
                    last: [
                        vec_of(c.get(&"MainAt".into())).unwrap_or([0.0; 3]),
                        vec_of(c.get(&"ConnectedAt".into())).unwrap_or([0.0; 3]),
                    ],
                    held: [vec_of(c.get(&"MainHeld".into())), vec_of(c.get(&"ConnectedHeld".into()))],
                    contraption: crate::kinetics::world::get_bool(c, "Contraption"),
                });
            }
        }
        Couplings { links }
    }

    fn save(&self) -> Compound {
        let list: Vec<Tag> = self
            .links
            .iter()
            .map(|l| {
                let mut c = Compound::new();
                c.insert("Dimension".into(), Tag::String(l.dimension.as_str().into()));
                c.insert("Main".into(), uuid_tag(l.carts[0]));
                c.insert("Connected".into(), uuid_tag(l.carts[1]));
                c.insert("Length".into(), crate::kinetics::world::f32_tag(l.length));
                c.insert("MainAt".into(), vec_tag(l.last[0]));
                c.insert("ConnectedAt".into(), vec_tag(l.last[1]));
                if l.contraption {
                    c.insert("Contraption".into(), Tag::Byte(1));
                }
                for (k, h) in [("MainHeld", l.held[0]), ("ConnectedHeld", l.held[1])] {
                    if let Some(v) = h {
                        c.insert(k.into(), vec_tag(v));
                    }
                }
                Tag::Compound(c)
            })
            .collect();
        let mut nbt = Compound::new();
        nbt.insert("Couplings".into(), Tag::List(list.into()));
        nbt
    }
}

static COUPLINGS: Saved<Couplings> = Saved::new();

/// The cart each player picked first (`CouplingHandlerClient.selectedCart`; kept on the server
/// here, as the click comes to it): player UUID, cart UUID.
static SELECTED: Mutex<Vec<(u128, u128)>> = Mutex::new(Vec::new());

// --- Syncing to clients. ---

#[derive(Debug, Clone, PayloadCodec)]
pub struct Shown {
    pub dimension: String,
    /// `first second` entity ids per coupling, `;` between.
    pub links: String,
}

static SEND: OnceLock<ToClient<Shown>> = OnceLock::new();
/// What the client draws: its dimension and the coupled carts' entity ids.
static CLIENT: Mutex<(String, Vec<[u32; 2]>)> = Mutex::new((String::new(), Vec::new()));
static DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_client_typed::<Shown>(PayloadId("create:couplings".into()), |packet, _cx| {
        let links = packet
            .links
            .split(';')
            .filter_map(|p| {
                let n: Vec<u32> = p.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                (n.len() == 2).then(|| [n[0], n[1]])
            })
            .collect();
        *CLIENT.lock().unwrap() = (packet.dimension.clone(), links);
        Ok(())
    });
    let _ = SEND.set(token);
}

fn sync(host: &mut dyn ServerHost, level: LevelRef, shown: &[[u32; 2]]) {
    let Some(token) = SEND.get() else { return };
    let packet = Shown {
        dimension: level.dimension_id().to_owned(),
        links: shown.iter().map(|[a, b]| format!("{a} {b}")).collect::<Vec<_>>().join(";"),
    };
    for p in level.online_players(&*host).unwrap_or_default() {
        let _ = token.send(host, p, &packet);
    }
}

// --- Clicks. ---

fn is_minecart(kind: &str) -> bool {
    kind.starts_with("minecraft:") && kind.ends_with("minecart")
}

fn status(host: &mut dyn ServerHost, player: Option<PlayerRef>, key: &str) {
    if let Some(p) = player {
        let _ = p.action_bar(host, Text::translate(format!("create.minecart_coupling.{key}"), Vec::new()));
    }
}

fn links_of(c: &Couplings, cart: u128) -> usize {
    c.links.iter().filter(|l| l.carts.contains(&cart)).count()
}

/// `handleInteractionWithMinecart`: a coupling or a wrench used on a cart.
pub fn entity_interact(host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if !is_minecart(event.kind) {
        return None;
    }
    let held = match &host {
        HostSide::Server(h) => event.stack.map(|s| crate::processing::items::item_id(&**h, s)),
        HostSide::Client(h) => event.stack.map(|s| crate::processing::items::item_id(&**h, s)),
    }?;
    let coupling = held == ITEM;
    if !coupling && held != "create:wrench" {
        return None;
    }
    match host {
        HostSide::Client(_) => {
            if coupling {
                return Some(InteractionResult::Success);
            }
            // The wrench takes couplings off a cart the client draws one on.
            let coupled = CLIENT.lock().unwrap().1.iter().any(|l| l.contains(&(event.entity as u32)));
            coupled.then_some(InteractionResult::Success)
        }
        HostSide::Server(host) => {
            let cart = host.entity(event.entity as u32)?;
            let uuid = cart.uuid(host)?;
            let player = host.players().acting_player();
            if coupling {
                clicked(host, player, cart, uuid);
                Some(InteractionResult::Success)
            } else {
                wrenched(host, player, uuid, event.dimension)
            }
        }
    }
}

fn clicked(host: &mut dyn ServerHost, player: Option<PlayerRef>, cart: EntityRef, uuid: u128) {
    if COUPLINGS.with(&*host, |c| links_of(c, uuid) >= 2) {
        status(host, player, "two_couplings_max");
        return;
    }
    let Some(p) = player else { return };
    let who = p.uuid();
    let first = {
        let mut s = SELECTED.lock().unwrap();
        let first = s.iter().find(|(w, _)| *w == who).map(|(_, c)| *c);
        s.retain(|(w, _)| *w != who);
        match first {
            Some(f) if f != uuid => Some(f),
            _ => {
                s.push((who, uuid));
                None
            }
        }
    };
    match first {
        None => selection_particles(host, cart),
        Some(f) => {
            if let Some(first) = host.entity_by_uuid(EntityUuid(f)) {
                selection_particles(host, cart);
                couple(host, Some(p), first, cart);
            } else {
                status(host, Some(p), "unloaded");
            }
        }
    }
}

/// `spawnSelectionParticles` (highlighted), from the server.
fn selection_particles(host: &mut dyn ServerHost, cart: EntityRef) {
    let Some(pos) = cart.position(&*host) else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(key) = crate::fx::particle("minecraft:end_rod") else { return };
    let _ = level.send_particles(host, &mod_api::ParticleOptions::simple(key), None, [pos[0], pos[1] + 0.35, pos[2]], [0.45, 0.15, 0.45], 0.0, 30);
}

/// `tryToCoupleCarts` with no player: a cart assembler couples the two carts its contraption
/// stands on. The first leads (the contraption rides it).
pub fn couple_for_contraption(host: &mut dyn ServerHost, level: LevelRef, first: EntityRef, second: EntityRef, at: [[f64; 3]; 2]) -> bool {
    couple_as(host, None, first, second, Some((level, at)))
}

/// `tryToCoupleCarts`.
fn couple(host: &mut dyn ServerHost, player: Option<PlayerRef>, first: EntityRef, second: EntityRef) -> bool {
    couple_as(host, player, first, second, None)
}

/// `made_at`: made for a contraption in that level, with the carts at those places (else by a
/// player, in the player's level).
fn couple_as(
    host: &mut dyn ServerHost,
    player: Option<PlayerRef>,
    first: EntityRef,
    second: EntityRef,
    made_at: Option<(LevelRef, [[f64; 3]; 2])>,
) -> bool {
    let contraption = made_at.is_some();
    let level = made_at.map(|(l, _)| l);
    // A contraption's carts were just put on their assemblers' centres; a teleport isn't seen
    // until the next tick, so their old positions would round the length down.
    let positions = match made_at {
        Some((_, at)) => (Some(at[0]), Some(at[1])),
        None => (first.position(&*host), second.position(&*host)),
    };
    let (Some(a), Some(b)) = positions else {
        status(host, player, "unloaded");
        return false;
    };
    let mut distance = dist(a, b) as i32;
    if distance < 2 {
        // A contraption coupling shorter than 2 isn't made.
        if contraption {
            return false;
        }
        distance = 2;
    }
    if distance > MAX_LENGTH {
        status(host, player, "too_far");
        return false;
    }
    let (Some(ua), Some(ub)) = (first.uuid(host), second.uuid(host)) else {
        return false;
    };
    // The level's own dimension: in a level tick `host.dimension()` isn't the level's.
    let dimension = level.map_or_else(|| host.dimension().to_owned(), |l| l.dimension_id().to_owned());
    let answer = COUPLINGS.with(&*host, |c| {
        if links_of(c, ua) >= 2 || links_of(c, ub) >= 2 {
            return Err("two_couplings_max");
        }
        if c.links.iter().any(|l| l.carts.contains(&ua) && l.carts.contains(&ub)) {
            return Err("");
        }
        // `no_loops`: the second cart can't already be in the first's chain.
        let mut seen = vec![ua];
        let mut frontier = vec![ua];
        while let Some(at) = frontier.pop() {
            for l in c.links.iter().filter(|l| l.carts.contains(&at)) {
                let other = if l.carts[0] == at { l.carts[1] } else { l.carts[0] };
                if other == ub {
                    return Err("no_loops");
                }
                if !seen.contains(&other) && seen.len() < 1000 {
                    seen.push(other);
                    frontier.push(other);
                }
            }
        }
        Ok(())
    });
    if let Err(key) = answer {
        if !key.is_empty() {
            status(host, player, key);
        }
        return false;
    }
    if let Some(p) = player
        && !p.is_creative(&*host).unwrap_or(false)
    {
        let living = mod_api::LivingRef::new(p.entity());
        for hand in [mod_api::Hand::Main, mod_api::Hand::Off] {
            if let Some(s) = living.hand_item(&*host, hand)
                && crate::processing::items::item_id(&*host, &s) == ITEM
            {
                let _ = living.set_hand_item(host, hand, s.shrink(1));
                break;
            }
        }
    }
    COUPLINGS.with_mut(&*host, |c| {
        c.links.push(Link { dimension, carts: [ua, ub], length: distance as f32, last: [a, b], held: [None, None], contraption })
    });
    DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
    true
}

/// `onWrenchInteractOnMinecart`: the cart's couplings come off and back to the player.
fn wrenched(host: &mut dyn ServerHost, player: Option<PlayerRef>, uuid: u128, dimension: &str) -> Option<InteractionResult> {
    let (all, removed) = COUPLINGS.with(&*host, |c| {
        let mine = c.links.iter().filter(|l| l.carts.contains(&uuid));
        let all = mine.clone().count();
        (all, mine.filter(|l| !l.contraption).count())
    });
    if all == 0 {
        return None;
    }
    let level = host.level(dimension);
    let mut freed = Vec::new();
    COUPLINGS.with_mut(&*host, |c| {
        c.links.retain(|l| {
            let keep = !l.carts.contains(&uuid);
            if !keep {
                freed.push(l.clone());
            }
            keep
        })
    });
    if let Some(level) = level {
        for l in &freed {
            release(host, level, l);
        }
    }
    DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
    status(host, player, "removed");
    if let Some(p) = player
        && !p.is_creative(&*host).unwrap_or(false)
        && removed > 0
        && let Some(stack) = coupling_stack(&*host, removed as u32)
    {
        let pos = p.entity().position(&*host);
        if !give(host, p, &stack)
            && let (Some(level), Some(pos)) = (level, pos)
        {
            let _ = level.spawn_item_with_motion(host, pos[0], pos[1], pos[2], stack, [0.0; 3], 0);
        }
    }
    Some(InteractionResult::Success)
}

fn coupling_stack(host: &dyn ServerHost, count: u32) -> Option<ItemStack> {
    let key = host.item_key(&crate::processing::items::ident(ITEM)?)?;
    ItemStack::new(key, count)
}

/// `Inventory.placeItemBackInInventory`, near enough: the first slot that takes it.
fn give(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) -> bool {
    let uuid = player.uuid();
    for slot in 0..36 {
        let place = mod_api::ItemPlace::PlayerSlot { player: uuid, slot };
        let ok = mod_api::HostTransaction::transaction(host, |host, tx| {
            let n = place.insert(host, tx, &mod_api::ItemResource::of(stack), stack.count());
            if n == stack.count() { Ok(()) } else { Err(()) }
        });
        if ok.is_ok() {
            return true;
        }
    }
    false
}

/// The cart `main` leads through a contraption coupling (`getCoupledCartsIfPresent`'s second).
pub fn contraption_partner(host: &dyn ServerHost, main: u128) -> Option<u128> {
    COUPLINGS.with(host, |c| c.links.iter().find(|l| l.contraption && l.carts[0] == main).map(|l| l.carts[1]))
}

/// The cart is in a coupling made for a contraption (`isCoupledThroughContraption`).
pub fn coupled_through_contraption(host: &dyn ServerHost, cart: u128) -> bool {
    COUPLINGS.with(host, |c| c.links.iter().any(|l| l.contraption && l.carts.contains(&cart)))
}

/// Takes off the contraption coupling `main` leads (`removeConnection` on both carts).
pub fn remove_contraption_coupling(host: &mut dyn ServerHost, main: u128) {
    let mut freed = Vec::new();
    COUPLINGS.with_mut(&*host, |c| {
        c.links.retain(|l| {
            let keep = !(l.contraption && l.carts[0] == main);
            if !keep {
                freed.push(l.clone());
            }
            keep
        })
    });
    for l in &freed {
        if let Some(level) = host.level(&l.dimension.clone()) {
            release(host, level, l);
        }
    }
    DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A held cart goes on with the motion it had.
fn release(host: &mut dyn ServerHost, _level: LevelRef, l: &Link) {
    for (i, held) in l.held.iter().enumerate() {
        if let Some(v) = held
            && let Some(e) = host.entity_by_uuid(EntityUuid(l.carts[i]))
        {
            let _ = e.set_velocity(host, *v);
        }
    }
}

// --- Physics. ---

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// `VecHelper.clamp`: no longer than `max`.
fn clamp(v: [f64; 3], max: f64) -> [f64; 3] {
    let l = length(v);
    if l > max && l > 0.0 { scale(v, max / l) } else { v }
}

/// `VecHelper.intersectSphere`: where the ray from `origin` along `axis` meets the sphere.
fn intersect_sphere(origin: [f64; 3], axis: [f64; 3], center: [f64; 3], radius: f64) -> Option<[f64; 3]> {
    if radius <= 0.0 {
        return None;
    }
    let l = length(axis);
    if l == 0.0 {
        return None;
    }
    let dir = scale(axis, 1.0 / l);
    let oc = sub(origin, center);
    let b = dot(dir, oc);
    let disc = b * b - (dot(oc, oc) - radius * radius);
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let t = if -b - s >= 0.0 { -b - s } else { -b + s };
    Some(add(origin, scale(dir, t)))
}

/// `VecHelper.project`.
fn project(v: [f64; 3], onto: [f64; 3]) -> [f64; 3] {
    let d = dot(onto, onto);
    if d == 0.0 { [0.0; 3] } else { scale(onto, dot(v, onto) / d) }
}

/// `followLinkOnRail`.
fn follow_link_on_rail(link: [f64; 3], cart: [f64; 3], diff: f64, rail: [f64; 3]) -> [f64; 3] {
    let d = dot(rail, link);
    if d.is_nan() || d == 0.0 || diff == 0.0 {
        return cart;
    }
    let axis = scale(rail, -d.signum());
    let center = add(cart, link);
    let radius = length(link) - diff;
    intersect_sphere(cart, axis, center, radius).unwrap_or_else(|| add(cart, project(link, axis)))
}

/// The rail shape the cart at `pos` stands on (`getCurrentRailPosition`'s rail).
fn rail_at(host: &dyn ServerHost, level: LevelRef, pos: [f64; 3]) -> Option<String> {
    let mut at = pos.map(|v| v.floor() as i32);
    if !crate::contraptions::cart::in_rails(host, level, at) {
        at[1] -= 1;
    }
    if !crate::contraptions::cart::in_rails(host, level, at) {
        return None;
    }
    level.block_property(host, at, "shape")
}

/// A cart a contraption holds still (`MinecartController.isStalled(false)`).
fn stalled_by_contraption(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> bool {
    host.level_structures(level).into_iter().any(|sid| {
        host.structure_info(sid).is_some_and(|i| {
            i.kind == crate::contraptions::cart::KIND
                && crate::contraptions::cart::uuid_of(&i.data) == Some(uuid)
                && crate::contraptions::actors::shown(&i.data).stalled
        })
    })
}

const MAX_SPEED: f64 = 0.4;

/// The couplings of `level`: carts gone, stalls passed on, the pull back to length, the clients'
/// copy.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    let links: Vec<(usize, Link)> = COUPLINGS.with(&*host, |c| {
        c.links.iter().cloned().enumerate().filter(|(_, l)| l.dimension == dim).collect()
    });
    if links.is_empty() {
        if DIRTY.swap(false, std::sync::atomic::Ordering::Relaxed) {
            sync(host, level, &[]);
        }
        return;
    }
    let mut shown = Vec::new();
    let mut gone: Vec<usize> = Vec::new();
    let mut updates: Vec<(usize, Link)> = Vec::new();
    for (index, link) in links.iter().take(256) {
        let carts = link.carts.map(|u| host.entity_by_uuid(EntityUuid(u)));
        let [Some(a), Some(b)] = carts else {
            // A cart missing where its place is loaded is gone: its coupling drops there.
            for (i, c) in carts.iter().enumerate() {
                let p = link.last[i];
                if c.is_none() && level.is_loaded(&*host, p.map(|v| v.floor() as i32)) {
                    let mid = scale(add(link.last[0], link.last[1]), 0.5);
                    if !link.contraption
                        && let Some(stack) = coupling_stack(&*host, 1)
                    {
                        let _ = level.spawn_item_with_motion(host, mid[0], mid[1] + 0.5, mid[2], stack, [0.0; 3], 10);
                    }
                    release(host, level, link);
                    gone.push(*index);
                    break;
                }
            }
            continue;
        };
        shown.push([a.id(), b.id()]);
        let mut l = link.clone();
        step(host, level, [a, b], &mut l);
        if l != *link {
            updates.push((*index, l));
        }
    }
    if !gone.is_empty() || !updates.is_empty() {
        COUPLINGS.with_mut(&*host, |c| {
            for (i, l) in updates {
                if let Some(slot) = c.links.get_mut(i) {
                    *slot = l;
                }
            }
            let mut i = 0;
            c.links.retain(|_| {
                let keep = !gone.contains(&i);
                i += 1;
                keep
            });
        });
    }
    if !gone.is_empty() {
        DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let time = level.game_time(&*host).unwrap_or(0);
    if DIRTY.swap(false, std::sync::atomic::Ordering::Relaxed) || time % 20 == 0 {
        sync(host, level, &shown);
    }
}

/// One tick of a coupled pair (`MinecartController.tick`'s internal stall, `tickCoupling`).
fn step(host: &mut dyn ServerHost, level: LevelRef, carts: [EntityRef; 2], l: &mut Link) {
    let pos = carts.map(|c| c.position(&*host).unwrap_or([0.0; 3]));
    l.last = pos;
    // A cart stalled by its contraption holds the other still; let go, it goes on.
    let external = l.carts.map(|u| stalled_by_contraption(&*host, level, u));
    for i in 0..2 {
        let hold = external[1 - i] && !external[i];
        match (hold, l.held[i]) {
            (true, None) => {
                l.held[i] = Some(carts[i].velocity(&*host).unwrap_or([0.0; 3]));
                let _ = carts[i].set_velocity(host, [0.0; 3]);
            }
            (true, Some(_)) => {
                let _ = carts[i].set_velocity(host, [0.0; 3]);
            }
            (false, Some(v)) => {
                let _ = carts[i].set_velocity(host, v);
                l.held[i] = None;
            }
            (false, None) => {}
        }
    }
    let can_move = [0, 1].map(|i| !external[i] && l.held[i].is_none());
    soft_step(host, level, carts, pos, can_move, f64::from(l.length));
    hard_step(host, level, carts, can_move, f64::from(l.length));
}

/// `softCollisionStep`: the motions bend so the next positions keep the length.
fn soft_step(host: &mut dyn ServerHost, level: LevelRef, carts: [EntityRef; 2], pos: [[f64; 3]; 2], can: [bool; 2], len: f64) {
    if !can[0] && !can[1] {
        return;
    }
    let mut motions = carts.map(|c| clamp(c.velocity(&*host).unwrap_or([0.0; 3]), 1.0));
    let next = [add(pos[0], motions[0]), add(pos[1], motions[1])];
    let shapes = [rail_at(&*host, level, next[0]), rail_at(&*host, level, next[1])];
    let stress = len - dist(next[0], next[1]);
    if stress.abs() < 1.0e-5 {
        return;
    }
    for i in 0..2 {
        let o = 1 - i;
        let link = sub(next[o], next[i]);
        let mut magnitude = -stress / 2.0;
        if can[i] != can[o] {
            magnitude = if !can[i] { 0.0 } else { magnitude * 2.0 };
        }
        if !can[i] {
            continue;
        }
        let correction = match &shapes[i] {
            Some(shape) => sub(follow_link_on_rail(link, next[i], magnitude, crate::contraptions::cart::rail_vec(shape)), next[i]),
            None => {
                let l = length(link);
                if l == 0.0 { [0.0; 3] } else { scale(link, magnitude / l) }
            }
        };
        motions[i] = add(motions[i], clamp(correction, MAX_SPEED));
    }
    for i in 0..2 {
        if can[i] {
            let _ = carts[i].set_velocity(host, clamp(motions[i], MAX_SPEED));
        }
    }
}

/// `hardCollisionStep`: past an eighth of a block the carts are moved back to the length along
/// their rails, the free one first.
fn hard_step(host: &mut dyn ServerHost, level: LevelRef, carts: [EntityRef; 2], can: [bool; 2], len: f64) {
    let (order, can) = if !can[1] && can[0] { ([1usize, 0usize], [can[1], can[0]]) } else { ([0, 1], can) };
    let mut first_loop = true;
    for current in [1usize, 0, 1] {
        let me = carts[order[current]];
        let other = carts[order[1 - current]];
        let (Some(p), Some(q)) = (me.position(&*host), other.position(&*host)) else {
            return;
        };
        let stress = len - dist(p, q);
        if stress.abs() < 0.125 {
            continue;
        }
        let link = sub(q, p);
        let mut magnitude = if first_loop { -stress / 2.0 } else { -stress };
        if !can[current] {
            magnitude /= 2.0;
        }
        let shape = rail_at(&*host, level, p);
        let correction = match &shape {
            Some(s) => sub(follow_link_on_rail(link, p, magnitude, crate::contraptions::cart::rail_vec(s)), p),
            None => {
                let l = length(link);
                if l == 0.0 { [0.0; 3] } else { scale(link, magnitude / l) }
            }
        };
        let correction = clamp(correction, MAX_RESOLVE_SPEED.min(MAX_SPEED));
        let mut to = add(p, correction);
        // On a slope the cart keeps to the rail's height (`moveCartAlongTrack`).
        if let Some(s) = &shape
            && let Some(dir) = s.strip_prefix("ascending_")
        {
            let rise = match dir {
                "east" => correction[0],
                "west" => -correction[0],
                "south" => correction[2],
                "north" => -correction[2],
                _ => 0.0,
            };
            to[1] += rise;
        }
        // `setPos` keeps the cart's motion; a teleport clears it, so it is put back.
        let v = me.velocity(&*host).unwrap_or([0.0; 3]);
        let _ = me.teleport_to(host, to, None);
        let _ = me.set_velocity(host, if shape.is_none() { scale(v, 0.95) } else { v });
        first_loop = false;
    }
}

// --- Drawing. ---

/// A 3×4 affine transform, row-major, as `PoseStack` builds it.
#[derive(Clone, Copy)]
struct Pose([[f64; 4]; 3]);

impl Pose {
    const IDENTITY: Pose = Pose([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);

    fn then(self, m: [[f64; 4]; 3]) -> Pose {
        let a = self.0;
        let mut out = [[0.0; 4]; 3];
        for (r, row) in out.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| a[r][k] * m[k][c]).sum::<f64>() + if c == 3 { a[r][3] } else { 0.0 };
            }
        }
        Pose(out)
    }

    fn translate(self, t: [f64; 3]) -> Pose {
        self.then([[1.0, 0.0, 0.0, t[0]], [0.0, 1.0, 0.0, t[1]], [0.0, 0.0, 1.0, t[2]]])
    }

    fn scale_x(self, s: f64) -> Pose {
        self.then([[s, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]])
    }

    fn rotate_y(self, deg: f64) -> Pose {
        let (s, c) = deg.to_radians().sin_cos();
        self.then([[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0]])
    }

    fn rotate_z(self, deg: f64) -> Pose {
        let (s, c) = deg.to_radians().sin_cos();
        self.then([[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]])
    }

    fn flat(self) -> [f32; 12] {
        let m = self.0;
        std::array::from_fn(|i| m[i / 4][i % 4] as f32)
    }
}

/// `CouplingRenderer.renderCoupling`: an attachment and a ring at each cart's end facing the
/// other, and the connector stretched between them.
pub fn world_draw(host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
    let (dim, links) = CLIENT.lock().unwrap().clone();
    if links.is_empty() || dim != host.dimension() {
        return;
    }
    let models = &crate::features::shared().models;
    let (Some(attachment), Some(ring), Some(connector)) = (
        models.get("coupling_attachment", Dir::North),
        models.get("coupling_ring", Dir::North),
        models.get("coupling_connector", Dir::North),
    ) else {
        return;
    };
    let Some(level) = host.level(host.dimension()) else { return };
    for [a, b] in links {
        let (Some(ea), Some(eb)) = (host.entity(a), host.entity(b)) else { continue };
        let at = |e: EntityRef| e.position(host);
        let (Some(pa), Some(pb)) = (at(ea), at(eb)) else { continue };
        // Each end 13/16 from the cart's middle towards the other, at the cart's middle height.
        let end = |p: [f64; 3], q: [f64; 3]| {
            let d = [q[0] - p[0], 0.0, q[2] - p[2]];
            let l = length(d).max(1.0e-4);
            [p[0] + d[0] / l * 0.8125, p[1] + 0.5, p[2] + d[2] / l * 0.8125]
        };
        let (ends, light) = ([end(pa, pb), end(pb, pa)], |p: [f64; 3]| {
            let at = p.map(|v| v.floor() as i32);
            let get = |layer| level.brightness(host, layer, at).unwrap_or(15).clamp(0, 15) as u8;
            LightCoords::new(get(mod_api::LightLayer::Block), get(mod_api::LightLayer::Sky)).unwrap_or(LightCoords::FULL_BRIGHT)
        });
        let diff = sub(ends[1], ends[0]);
        let yaw = -diff[2].atan2(diff[0]).to_degrees();
        let pitch = diff[1].atan2((diff[0] * diff[0] + diff[2] * diff[2]).sqrt()).to_degrees();
        let overlay = Overlay::NONE;
        for (i, e) in ends.iter().enumerate() {
            let face = if i == 0 { yaw } else { yaw + 180.0 };
            let origin = e.map(|v| v.floor());
            let local = sub(*e, origin);
            let pose = Pose::IDENTITY.translate(local).rotate_y(face);
            let lc = light(*e);
            let _ = event.draw.draw_model_instances(attachment, &[ModelInstance::new(origin, pose.flat(), 0xFFFF_FFFF, lc, overlay)]);
            let _ = event.draw.draw_model_instances(ring, &[ModelInstance::new(origin, pose.flat(), 0xFFFF_FFFF, lc, overlay)]);
        }
        let origin = ends[0].map(|v| v.floor());
        let pose = Pose::IDENTITY
            .translate(sub(ends[0], origin))
            .rotate_y(yaw)
            .rotate_z(pitch)
            .scale_x(length(diff));
        let _ = event.draw.draw_model_instances(
            connector,
            &[ModelInstance::new(origin, pose.flat(), 0xFFFF_FFFF, light(ends[0]), overlay)],
        );
    }
}
