//! The server's side: saving a selection (`SchematicExport`), uploads to a table
//! (`ServerSchematicLoader`), the table's block entity and menu (`SchematicTableBlockEntity`,
//! `SchematicTableMenu`), the item's placement sync (`SchematicSyncPacket`) and the creative
//! print (`SchematicPlacePacket`).
//!
//! The work that can be big (reading a selection from the world, printing) runs as jobs over
//! level ticks with a block budget per tick, so no wasm call runs long. The jobs and the bytes
//! of an upload in progress live in memory only, as Create keeps an open file and its
//! `activeUploads`: a restart drops them and the table goes back to idle.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, BlockUpdateFlags, Compound,
    ConfigPath, Host, HostTransaction, LevelRef, MenuButtonEvent, MenuSlotRulesEvent, ModContainer, PlayerRef, Registrar,
    Screen, ScreenDrawEvent, ScreenEvent, ServerHost, Tag, Text,
};

use super::printer::Printer;
use super::template::{Builder, Entity, Schematic, State};
use super::transform::Settings;
use super::{FilePiece, Item, Upload, SEND_FILE};

/// Blocks read from the world per tick by a save.
const EXPORT_BUDGET: usize = 8192;
/// Blocks placed per tick by a creative print.
const PRINT_BUDGET: usize = 4096;
/// File pieces sent per tick.
const SEND_BUDGET: usize = 256;
/// Bytes per file piece to the client.
const PIECE: usize = 4000;
pub const UPLOADS: &str = "uploaded_schematics";

/// A save in progress: the selection read block by block.
struct ExportJob {
    player: PlayerRef,
    dim: String,
    name: String,
    lo: [i32; 3],
    hi: [i32; 3],
    convert: bool,
    next: usize,
    builder: Builder,
}

/// An upload to a table (`SchematicUploadEntry`): the bytes so far, the size the client said,
/// and ticks since its last write.
struct UploadEntry {
    bytes: Vec<u8>,
    size: u64,
    dim: String,
    table: [i32; 3],
    idle: u32,
}

/// A creative print in progress.
struct PrintJob {
    dim: String,
    printer: Printer,
}

static EXPORTS: Mutex<Vec<ExportJob>> = Mutex::new(Vec::new());
static ACTIVE: Mutex<Option<HashMap<String, UploadEntry>>> = Mutex::new(None);
static PRINTS: Mutex<Vec<PrintJob>> = Mutex::new(Vec::new());
static OUTGOING: Mutex<Vec<(PlayerRef, FilePiece)>> = Mutex::new(Vec::new());
static TABLE_KEY: OnceLock<mod_api::BlockKey> = OnceLock::new();

fn with_active<R>(f: impl FnOnce(&mut HashMap<String, UploadEntry>) -> R) -> R {
    let mut guard = ACTIVE.lock().unwrap();
    f(guard.get_or_insert_with(HashMap::new))
}

pub fn register(registrar: &mut dyn Registrar) {
    let ty = registrar.block_entity_type("schematic_table").blocks(&["schematic_table"]).build();
    let _ = registrar.block_entity_part(&ty, TableEntity);
    let key = registrar.block_key(super::TABLE);
    let _ = TABLE_KEY.set(key);
    registrar.menu_part(super::TABLE_MENU, TableMenu);
    registrar.block_container(
        &key,
        ModContainer {
            slots: 2,
            faces: Default::default(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            menu: Some(super::TABLE_MENU.into()),
        },
    );
}

fn path(p: &str) -> Option<ConfigPath> {
    ConfigPath::new(p).ok()
}

fn player_name(host: &dyn Host, player: PlayerRef) -> Option<String> {
    player.entity().name(host)
}

/// A name a file may have here: one path part, ending `.nbt`.
pub fn valid_file(name: &str) -> bool {
    name.ends_with(".nbt") && !name.contains('/') && !name.contains('\\') && path(name).is_some()
}

// --- Saving a selection. ---

/// `SchematicAndQuillHandler.saveSchematic` and `InstantSchematicPacket`: read the box from
/// `a` to `b` over the next ticks, then send the file back (and with `convert`, keep it as an
/// upload and turn the quill into a schematic).
pub fn start_export(host: &mut dyn ServerHost, player: PlayerRef, name: &str, a: [i32; 3], b: [i32; 3], convert: bool) {
    if !valid_file(name) {
        return;
    }
    let Some(level) = player.level(&*host) else { return };
    let lo = [0, 1, 2].map(|i| a[i].min(b[i]));
    let hi = [0, 1, 2].map(|i| a[i].max(b[i]));
    // The quill's range is at most 100 out, so a box is never more than ~200 wide; refuse
    // anything bigger than that from a modified client.
    if (0..3).any(|i| hi[i] - lo[i] > 256) {
        return;
    }
    if convert && super::held_server(&*host, player, super::SCHEMATIC_AND_QUILL).is_none() {
        return;
    }
    EXPORTS.lock().unwrap().push(ExportJob {
        player,
        dim: level.dimension_id().to_owned(),
        name: name.to_owned(),
        lo,
        hi,
        convert,
        next: 0,
        builder: Builder::new(),
    });
}

fn export_step(host: &mut dyn ServerHost, level: LevelRef, job: &mut ExportJob) -> bool {
    let size = [0, 1, 2].map(|i| job.hi[i] - job.lo[i] + 1);
    let total = size[0] as usize * size[1] as usize * size[2] as usize;
    let end = (job.next + EXPORT_BUDGET).min(total);
    for n in job.next..end {
        let (x, rest) = (n % size[0] as usize, n / size[0] as usize);
        let (z, y) = (rest % size[2] as usize, rest / size[2] as usize);
        let local = [x as i32, y as i32, z as i32];
        let pos = [job.lo[0] + local[0], job.lo[1] + local[1], job.lo[2] + local[2]];
        let Some(state) = level.block_state(&*host, pos) else { continue };
        let Some(text) = host.block_state_string(state) else { continue };
        let parsed = State::parse(&text);
        // `fillFromWorld(.., Blocks.AIR)`: only plain air is left out.
        if parsed.name == "minecraft:air" {
            continue;
        }
        let nbt = if mod_api::backend_of(&*host).and_then(|b| b.block_state_has_block_entity(state)) == Some(true) {
            host.block_entity(level, pos).and_then(|e| e.data(&*host)).map(|mut d| {
                for k in ["x", "y", "z"] {
                    d.remove(&k.into());
                }
                if d.get(&"id".into()).is_none()
                    && let Some(id) = mod_api::backend_of(&*host).and_then(|b| b.block_state_block_entity_type(state))
                {
                    d.insert("id".into(), Tag::String(id.as_str().into()));
                }
                d
            })
        } else {
            None
        };
        let full = mod_api::backend_of(&*host).and_then(|b| b.block_state_solid_render(state)) == Some(true);
        job.builder.add(local, parsed, nbt, full);
    }
    job.next = end;
    end >= total
}

/// The entities in the box (`fillEntityList`): every one but players, in the template's frame.
fn export_entities(host: &mut dyn ServerHost, level: LevelRef, lo: [i32; 3], hi: [i32; 3]) -> Vec<Entity> {
    let min = lo.map(f64::from);
    let max = hi.map(|v| v as f64 + 1.0);
    let found = level.entities_in(&*host, min, max).unwrap_or_default();
    let mut out = Vec::new();
    for e in found {
        let kind = e.kind(&*host).map(|k| k.id(&*host));
        let Some(kind) = kind else { continue };
        if kind == "minecraft:player" {
            continue;
        }
        let Some(at) = e.position(&*host) else { continue };
        let Some(mut nbt) = e.nbt(host) else { continue };
        if nbt.get(&"id".into()).is_none() {
            nbt.insert("id".into(), Tag::String(kind.as_str().into()));
        }
        nbt.remove(&"UUID".into());
        let pos = [at[0] - lo[0] as f64, at[1] - lo[1] as f64, at[2] - lo[2] as f64];
        let block_pos = [0, 1, 2].map(|i| at[i].floor() as i32 - lo[i]);
        out.push(Entity { pos, block_pos, nbt });
    }
    out
}

fn finish_export(host: &mut dyn ServerHost, level: LevelRef, job: ExportJob) {
    let size = [0, 1, 2].map(|i| job.hi[i] - job.lo[i] + 1);
    let entities = export_entities(host, level, job.lo, job.hi);
    let version = host.server_data_version();
    let mut schematic = job.builder.finish(size, entities, version);
    schematic.replace_structure_void_with_air();
    let bytes = schematic.to_file();
    let mut status = String::new();
    if job.convert {
        let owner = player_name(&*host, job.player).unwrap_or_default();
        let ok = write_upload(host, &owner, &job.name, &bytes);
        let quill = super::held_server(&*host, job.player, super::SCHEMATIC_AND_QUILL).is_some();
        if ok && quill {
            if let Some(stack) = super::new_schematic(&job.name, &owner, size) {
                let _ = mod_api::LivingRef::new(job.player.entity()).set_hand_item(host, mod_api::Hand::Main, Some(stack));
            }
        } else {
            status = "schematicAndQuill.instant_failed".into();
        }
    }
    queue_file(job.player, &job.name, &bytes, &status);
}

fn queue_file(player: PlayerRef, name: &str, bytes: &[u8], status: &str) {
    let total = bytes.len().div_ceil(PIECE).max(1);
    let mut out = OUTGOING.lock().unwrap();
    for i in 0..total {
        let data = bytes[i * PIECE..((i + 1) * PIECE).min(bytes.len())].to_vec();
        out.push((
            player,
            FilePiece {
                name: name.to_owned(),
                index: i as i32,
                total: total as i32,
                data,
                status: if i + 1 == total { status.to_owned() } else { String::new() },
            },
        ));
    }
}

/// `tryDeleteOldestSchematic` then the write: at most `MAX_SCHEMATICS` files per player.
fn write_upload(host: &mut dyn ServerHost, owner: &str, name: &str, bytes: &[u8]) -> bool {
    let Some(folder) = path(&format!("{UPLOADS}/{owner}")) else { return false };
    let Some(file) = path(&format!("{UPLOADS}/{owner}/{name}")) else { return false };
    let files = host.world_data_files();
    let _ = files.delete(&file);
    delete_oldest(files, &folder, owner);
    files.write(&file, bytes).is_ok()
}

fn delete_oldest(files: &dyn mod_api::ConfigFiles, folder: &ConfigPath, owner: &str) {
    let mut entries = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = files.list(folder, after.as_deref(), 256).unwrap_or_default();
        if page.is_empty() {
            break;
        }
        after = page.last().map(|e| e.name.clone());
        entries.extend(page.into_iter().filter(|e| e.stat.kind == mod_api::ConfigEntryKind::File));
        if entries.len() > 4096 {
            break;
        }
    }
    if entries.len() >= super::MAX_SCHEMATICS
        && let Some(oldest) = entries.iter().min_by_key(|e| e.stat.modified_millis)
        && let Some(p) = path(&format!("{UPLOADS}/{owner}/{}", oldest.name))
    {
        let _ = files.delete(&p);
    }
}

/// The uploaded file a schematic item names (`SchematicItem.loadSchematic` on the server).
pub fn load_upload(host: &dyn ServerHost, owner: &str, file: &str) -> Option<Schematic> {
    if !valid_file(file) {
        return None;
    }
    let p = path(&format!("{UPLOADS}/{owner}/{file}"))?;
    let bytes = host.world_data_files().read(&p).ok()?;
    Schematic::from_file(&bytes).ok()
}

/// A schematic's palette and block entity data brought up to this game's version (the
/// structure template's datafix on load), when the file is older.
pub fn upgrade(host: &dyn ServerHost, schematic: &mut Schematic) {
    let current = host.server_data_version();
    let Some(version) = schematic.data_version.filter(|v| *v < current) else {
        // Files with no DataVersion are from before 1.9.4: vanilla upgrades them from 500.
        if schematic.data_version.is_none() {
            schematic.data_version = Some(500);
            upgrade(host, schematic);
        }
        return;
    };
    for s in &mut schematic.palette {
        if let Ok(up) = host.upgrade_block_state_nbt(version, s.to_legacy_nbt()) {
            *s = State::from_nbt(&up);
        }
    }
    for b in &mut schematic.blocks {
        if let Some(nbt) = b.nbt.take() {
            b.nbt = Some(host.upgrade_block_entity_nbt(version, nbt.clone()).unwrap_or(nbt));
        }
    }
    for e in &mut schematic.entities {
        if let Ok(up) = host.upgrade_entity_nbt(version, e.nbt.clone()) {
            e.nbt = up;
        }
    }
    schematic.data_version = Some(current);
}

// --- Uploads to a table. ---

fn table_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<mod_api::BlockEntityRef> {
    let state = level.block_state(host, pos)?;
    let name = host.block_state_string(state)?;
    if !name.starts_with(super::TABLE) {
        return None;
    }
    host.block_entity(level, pos)
}

fn set_uploading(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: Option<&str>, progress: f32) {
    let Some(entity) = table_at(&*host, level, pos) else { return };
    let mut data = Compound::new();
    data.insert("Uploading".into(), Tag::Byte(name.is_some() as i8));
    data.insert("Schematic".into(), Tag::String(name.unwrap_or("").into()));
    data.insert("Progress".into(), Tag::Float(progress.to_bits()));
    let _ = entity.merge_data(host, data);
    let _ = entity.set_data_slot(host, 0, name.is_some() as i32);
    let _ = entity.set_data_slot(host, 1, (progress * 1000.0) as i32);
    host.block_entity_sync(pos);
}

/// `SchematicUploadPacket.handle`.
pub fn upload(host: &mut dyn ServerHost, player: PlayerRef, p: Upload) {
    let Some(owner) = player_name(&*host, player) else { return };
    let id = format!("{owner}/{}", p.schematic);
    let Some(level) = player.level(&*host) else { return };
    match p.code {
        0 => {
            let Some(table) = super::three(&p.table) else { return };
            if !valid_file(&p.schematic) || p.size < 0 || p.size as u64 > 64 << 20 {
                return;
            }
            if with_active(|a| a.contains_key(&id)) {
                return;
            }
            let Some(entity) = table_at(&*host, level, table) else { return };
            // `startUpload`: the empty schematic is used up.
            let _ = host.transaction(|host, tx| entity.set_item_slot(host, tx, 0, None).map_err(|_| ()));
            set_uploading(host, level, table, Some(&p.schematic), 0.0);
            with_active(|a| {
                a.insert(
                    id,
                    UploadEntry {
                        bytes: Vec::with_capacity(p.size as usize),
                        size: p.size as u64,
                        dim: level.dimension_id().to_owned(),
                        table,
                        idle: 0,
                    },
                )
            });
        }
        1 => {
            let progress = with_active(|a| {
                let e = a.get_mut(&id)?;
                if e.bytes.len() + p.data.len() > e.size as usize {
                    return Some(Err(()));
                }
                e.bytes.extend_from_slice(&p.data);
                e.idle = 0;
                Some(Ok((e.table, e.bytes.len() as f32 / e.size.max(1) as f32)))
            });
            match progress {
                Some(Ok((table, f))) => set_uploading(host, level, table, Some(&p.schematic), f),
                Some(Err(())) => cancel(host, &id),
                None => {}
            }
        }
        2 => {
            let Some(e) = with_active(|a| a.remove(&id)) else { return };
            if e.dim != level.dimension_id() {
                return;
            }
            let size = Schematic::from_file(&e.bytes).map(|s| s.size).unwrap_or([0; 3]);
            let written = write_upload(host, &owner, &p.schematic, &e.bytes);
            set_uploading(host, level, e.table, None, 0.0);
            if !written {
                return;
            }
            let Some(entity) = table_at(&*host, level, e.table) else { return };
            if let Some(stack) = super::new_schematic(&p.schematic, &owner, size) {
                let _ = host.transaction(|host, tx| entity.set_item_slot(host, tx, 1, Some(stack.clone())).map_err(|_| ()));
            }
        }
        _ => {}
    }
}

fn cancel(host: &mut dyn ServerHost, id: &str) {
    let Some(e) = with_active(|a| a.remove(id)) else { return };
    if let Some(level) = host.level(&e.dim) {
        set_uploading(host, level, e.table, None, 0.0);
    }
}

// --- The item's placement. ---

/// `SchematicSyncPacket.handle`: the schematic in the slot (or the main hand for -1) takes the
/// placement.
pub fn sync(host: &mut dyn ServerHost, player: PlayerRef, slot: i32, deployed: bool, anchor: [i32; 3], settings: Settings) {
    let slot = if slot < 0 { player.selected_slot(&*host).unwrap_or(0) as i32 } else { slot };
    if !(0..36).contains(&slot) {
        return;
    }
    let Some(stack) = inventory_slot(&*host, player, slot) else { return };
    if stack.item().id(&*host) != super::SCHEMATIC {
        return;
    }
    let out = Item::with_placement(&stack, deployed, anchor, settings);
    let _ = player.set_inventory_slot(host, slot as u32, Some(out));
}

/// `SchematicPlacePacket.handle`: a creative player prints the schematic at once.
pub fn place(host: &mut dyn ServerHost, player: PlayerRef, slot: i32, anchor: [i32; 3], settings: Settings) {
    if player.is_creative(&*host) != Some(true) || !(0..36).contains(&slot) {
        return;
    }
    let Some(stack) = inventory_slot(&*host, player, slot) else { return };
    if stack.item().id(&*host) != super::SCHEMATIC {
        return;
    }
    let item = Item::of(&stack);
    let (Some(owner), Some(file)) = (item.owner, item.file) else { return };
    let Some(mut schematic) = load_upload(&*host, &owner, &file) else {
        return;
    };
    upgrade(&*host, &mut schematic);
    let Some(level) = player.level(&*host) else { return };
    let printer = Printer::new(&schematic, anchor, settings, super::CREATIVE_PRINT_INCLUDES_AIR);
    PRINTS.lock().unwrap().push(PrintJob { dim: level.dimension_id().to_owned(), printer });
}

/// `BlockHelper.placeSchematicBlock` for a creative print: the state, then its data.
pub fn place_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: &State, nbt: Option<&Compound>) -> bool {
    let Some(id) = host.block_state_id(&state.to_command()) else {
        return false;
    };
    let flags = BlockUpdateFlags::CLIENTS;
    if level.set_block(host, pos, id, flags).is_err() {
        return false;
    }
    if let Some(data) = nbt
        && let Some(entity) = host.block_entity(level, pos)
    {
        let mut data = data.clone();
        for k in ["x", "y", "z", "id"] {
            data.remove(&k.into());
        }
        let _ = entity.merge_data(host, data);
        host.block_entity_sync(pos);
    }
    true
}

pub fn summon(host: &mut dyn ServerHost, level: LevelRef, pos: [f64; 3], yaw: f32, nbt: &Compound) {
    let kind = match nbt.get(&"id".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => return,
    };
    let mut data = nbt.clone();
    for k in ["id", "UUID", "Pos"] {
        data.remove(&k.into());
    }
    if let Some(Tag::List(r)) = data.get(&"Rotation".into()).cloned() {
        let mut r = r;
        if let Some(first) = r.first_mut() {
            *first = Tag::Float(yaw.to_bits());
        }
        data.insert("Rotation".into(), Tag::List(r));
    }
    let _ = host.summon(level.dimension_id(), &kind, pos, data);
}

// --- Ticks. ---

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = level.dimension_id().to_owned();
    // Saves.
    let mut done = Vec::new();
    {
        let mut jobs = EXPORTS.lock().unwrap();
        let mut i = 0;
        while i < jobs.len() {
            if jobs[i].dim == dim && export_step(host, level, &mut jobs[i]) {
                done.push(jobs.remove(i));
            } else {
                i += 1;
            }
        }
    }
    for job in done {
        finish_export(host, level, job);
    }
    // Prints.
    {
        let mut jobs = std::mem::take(&mut *PRINTS.lock().unwrap());
        jobs.retain_mut(|job| job.dim != dim || !print_step(host, level, &mut job.printer));
        PRINTS.lock().unwrap().extend(jobs);
    }
    if dim != "minecraft:overworld" {
        return;
    }
    // Idle uploads (`ServerSchematicLoader.tick`).
    let timed_out: Vec<String> = with_active(|a| {
        a.iter_mut()
            .filter_map(|(id, e)| {
                e.idle += 1;
                (e.idle > super::IDLE_TIMEOUT).then(|| id.clone())
            })
            .collect()
    });
    for id in timed_out {
        cancel(host, &id);
    }
    // Files on their way to clients.
    let batch: Vec<_> = {
        let mut out = OUTGOING.lock().unwrap();
        let n = out.len().min(SEND_BUDGET);
        out.drain(..n).collect()
    };
    if let Some(token) = SEND_FILE.get() {
        for (player, piece) in batch {
            let _ = token.send(host, player, &piece);
        }
    }
}

/// One tick of a creative print: true when it is done.
fn print_step(host: &mut dyn ServerHost, level: LevelRef, printer: &mut Printer) -> bool {
    let mut budget = PRINT_BUDGET;
    while budget > 0 {
        match printer.next() {
            Some(super::printer::Target::Block { pos, state, nbt }) => {
                place_block(host, level, pos, &state, nbt.as_ref());
                budget -= 1;
            }
            Some(super::printer::Target::Entity { pos, yaw, nbt }) => {
                summon(host, level, pos, yaw, &nbt);
                budget = budget.saturating_sub(16);
            }
            None => return true,
        }
    }
    false
}

// --- The table's block entity and menu. ---

/// `SchematicTableBlockEntity` with `SchematicTableMenu`'s slot rules and screen layout. Data
/// slots: 0 uploading, 1 progress in thousandths, 2 whether the output slot holds a schematic,
/// 3 whether the input slot holds one.
struct TableEntity;

#[mod_api::horizon_part]
impl BlockPart for TableEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for TableEntity {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let uploading = matches!(event.entity.nbt.get(&"Uploading".into()), Some(Tag::Byte(b)) if *b != 0);
        let progress = match event.entity.nbt.get(&"Progress".into()) {
            Some(Tag::Float(b)) if uploading => (f32::from_bits(*b) * 1000.0) as i32,
            _ => 0,
        };
        let has = |i: usize| event.entity.items.get(i).is_some_and(|s| s.as_ref().is_some_and(|s| s.count() > 0));
        let want = [uploading as i32, progress, has(1) as i32, has(0) as i32];
        let mut changed = false;
        if event.entity.data.len() < want.len() {
            event.entity.data.resize(want.len(), 0);
            changed = true;
        }
        for (i, v) in want.iter().enumerate() {
            if event.entity.data[i] != *v {
                event.entity.data[i] = *v;
                changed = true;
            }
        }
        *event.reply = if changed { mod_api::BlockEntityTickReply::Changed } else { mod_api::BlockEntityTickReply::Unchanged };
    }

    /// The menu's layout (`SchematicTableMenu.addSlots`, `SchematicTableScreen.init`).
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let bg = crate::ui::textures::SCHEMATIC_TABLE;
        Some(Screen {
            width: bg.w,
            height: bg.h + 4.0 + crate::ui::textures::PLAYER_INVENTORY.h,
            slots: vec![Some([21.0, 59.0]), Some([166.0, 59.0])],
            inventory_x: 38.0,
            inventory_y: 107.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn mod_api::ClientHost, event: &mut ScreenDrawEvent<'_>) {
        super::table_screen::draw_background(host, event);
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, _event: &mut MenuButtonEvent<'_>) {}
}

/// `SchematicTableMenu`'s slots: the input takes schematics, the output nothing.
struct TableMenu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for TableMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        match event.slot {
            0 => {
                let id = event.stack.item().id(host);
                event.may_place = id == super::EMPTY_SCHEMATIC || id == super::SCHEMATIC_AND_QUILL || id == super::SCHEMATIC;
            }
            1 => event.may_place = false,
            _ => {}
        }
    }

}

fn inventory_slot(host: &dyn ServerHost, player: PlayerRef, slot: i32) -> Option<mod_api::ItemStack> {
    player.inventory_slots(host)?.into_iter().find(|(i, _)| *i as i32 == slot).map(|(_, s)| s)
}

/// A line to a player's chat (`sendSystemMessage`).
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: PlayerRef, text: Text) {
    let _ = player.tell(host, text);
}
