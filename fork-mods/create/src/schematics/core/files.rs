//! The client's schematics folder (`ClientSchematicLoader`): `horizon-mod-data/create/schematics/`
//! in the game folder (the mod's data files). It lists the files, keeps saved files the server
//! sends back, sends a file to a table in pieces, and loads files for the hologram.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, ConfigPath, Text};

use super::template::Schematic;
use super::{FilePiece, Upload, SEND_UPLOAD};

pub const FOLDER: &str = "schematics";

/// Pieces of files on their way in: name → (pieces by index, how many).
static INCOMING: Mutex<Option<HashMap<String, (Vec<Option<Vec<u8>>>, String)>>> = Mutex::new(None);
/// Whole files to write in the next client tick, and statuses to show.
static ARRIVED: Mutex<Vec<(String, Vec<u8>, String)>> = Mutex::new(Vec::new());
/// Uploads in progress: file, bytes, how far sent, the table.
static SENDING: Mutex<Vec<Sending>> = Mutex::new(Vec::new());
static CYCLE: Mutex<i32> = Mutex::new(0);
/// Loaded files for the hologram: name → the file's length when read and the schematic.
static CACHE: Mutex<Option<HashMap<String, (u64, Option<Schematic>)>>> = Mutex::new(None);

struct Sending {
    name: String,
    bytes: Vec<u8>,
    sent: usize,
    table: [i32; 3],
}

fn path(name: &str) -> Option<ConfigPath> {
    ConfigPath::new(&format!("{FOLDER}/{name}")).ok()
}

/// `NaturalOrderComparator`: runs of digits compare by value, the rest by character.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let (n2, m2) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let ord = n2.len().cmp(&m2.len()).then_with(|| n2.cmp(m2));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(c), Some(d)) => {
                let ord = c.cmp(&d);
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// `refresh` + `getAvailableSchematics`: the folder's `.nbt` files, naturally sorted.
pub fn available(host: &dyn ClientHost) -> Vec<String> {
    let files = host.data_files();
    let Ok(folder) = ConfigPath::new(FOLDER) else { return Vec::new() };
    let mut out = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..16 {
        let page = files.list(&folder, after.as_deref(), 256).unwrap_or_default();
        if page.is_empty() {
            break;
        }
        after = page.last().map(|e| e.name.clone());
        out.extend(
            page.into_iter()
                .filter(|e| e.stat.kind == mod_api::ConfigEntryKind::File && e.name.ends_with(".nbt"))
                .map(|e| e.name),
        );
    }
    out.sort_by(|a, b| natural_cmp(a, b));
    out
}

pub fn exists(host: &dyn ClientHost, name: &str) -> bool {
    path(name).is_some_and(|p| host.data_files().stat(&p).ok().flatten().is_some())
}

/// A schematic from the folder, cached until the file's length changes (`SchematicItem
/// .loadSchematic` on the client).
pub fn load(host: &dyn ClientHost, name: &str) -> Option<Schematic> {
    let p = path(name)?;
    let len = host.data_files().stat(&p).ok().flatten().map(|s| s.len)?;
    let mut guard = CACHE.lock().unwrap();
    let cache = guard.get_or_insert_with(HashMap::new);
    if let Some((l, s)) = cache.get(name)
        && *l == len
    {
        return s.clone();
    }
    let s = host.data_files().read(&p).ok().and_then(|b| Schematic::from_file(&b).ok());
    cache.insert(name.to_owned(), (len, s.clone()));
    s
}

/// A piece of a saved file from the server.
pub fn receive_piece(p: FilePiece) {
    if p.total <= 0 || p.total > 1 << 16 || p.index < 0 || p.index >= p.total {
        return;
    }
    let mut guard = INCOMING.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    let entry = map.entry(p.name.clone()).or_insert_with(|| (vec![None; p.total as usize], String::new()));
    if entry.0.len() != p.total as usize {
        *entry = (vec![None; p.total as usize], String::new());
    }
    entry.0[p.index as usize] = Some(p.data);
    if !p.status.is_empty() {
        entry.1 = p.status;
    }
    if entry.0.iter().all(Option::is_some) {
        let (pieces, status) = map.remove(&p.name).unwrap_or_default();
        let bytes: Vec<u8> = pieces.into_iter().flatten().flatten().collect();
        ARRIVED.lock().unwrap().push((p.name, bytes, status));
    }
}

/// `startNewUpload`: begin sending `name` to the table at `table`.
pub fn start_upload(host: &mut dyn ClientHost, name: &str, table: [i32; 3]) {
    if SENDING.lock().unwrap().iter().any(|s| s.name == name) {
        return;
    }
    let Some(p) = path(name) else { return };
    let Ok(bytes) = host.data_files().read(&p) else { return };
    // `isGZIPEncoded`.
    // `validateSizeLimitation`: only a server that isn't this game's own limits the size.
    let size = bytes.len() as u64;
    if !host.has_singleplayer_server() && size > super::MAX_TOTAL_SIZE_KB * 1000 {
        let _ = host.chat_line(
            Text::translate("create.schematics.uploadTooLarge".to_owned(), Vec::new())
                .append(Text::literal(format!(" ({} KB).", size / 1000))),
        );
        let _ = host.chat_line(
            Text::translate("create.schematics.maxAllowedSize".to_owned(), Vec::new())
                .append(Text::literal(format!(" {} KB", super::MAX_TOTAL_SIZE_KB))),
        );
        return;
    }
    if bytes.len() < 2 || bytes[0] != 0x1F || bytes[1] != 0x8B {
        let _ = host.chat_line(Text::translate("create.schematics.wrongFormat".to_owned(), Vec::new()));
        return;
    }
    if let Some(token) = SEND_UPLOAD.get() {
        let begin = Upload { code: 0, size: bytes.len() as i64, schematic: name.to_owned(), data: Vec::new(), table: table.to_vec() };
        let _ = token.send(host, &begin);
    }
    SENDING.lock().unwrap().push(Sending { name: name.to_owned(), bytes, sent: 0, table });
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let arrived = std::mem::take(&mut *ARRIVED.lock().unwrap());
    for (name, bytes, status) in arrived {
        if let Some(p) = path(&name) {
            let _ = host.data_files().write(&p, &bytes);
        }
        if status.is_empty() {
            super::status(host, "schematicAndQuill.saved", vec![Text::literal(name.clone())], None);
        } else {
            super::status(host, &status, Vec::new(), Some(0xFF5555));
        }
    }
    // `tick`: a piece every 11 ticks, as Create sends them.
    let mut sending = SENDING.lock().unwrap();
    if sending.is_empty() {
        return;
    }
    if host.local_player().is_none() {
        sending.clear();
        return;
    }
    let mut cycle = CYCLE.lock().unwrap();
    *cycle -= 1;
    if *cycle > 0 {
        return;
    }
    *cycle = 11;
    let Some(token) = SEND_UPLOAD.get() else { return };
    let mut finished = Vec::new();
    for (i, s) in sending.iter_mut().enumerate() {
        let end = (s.sent + super::MAX_PACKET_SIZE).min(s.bytes.len());
        let data = s.bytes[s.sent..end].to_vec();
        let n = data.len();
        if n > 0 {
            let write = Upload { code: 1, size: 0, schematic: s.name.clone(), data, table: s.table.to_vec() };
            let _ = token.send(host, &write);
        }
        s.sent = end;
        if n < super::MAX_PACKET_SIZE {
            let finish = Upload { code: 2, size: 0, schematic: s.name.clone(), data: Vec::new(), table: s.table.to_vec() };
            let _ = token.send(host, &finish);
            finished.push(i);
        }
    }
    for i in finished.into_iter().rev() {
        sending.remove(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_names_sort_by_value() {
        let mut v = vec!["house_10.nbt", "house_2.nbt", "house.nbt", "barn.nbt"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["barn.nbt", "house.nbt", "house_2.nbt", "house_10.nbt"]);
    }
}
