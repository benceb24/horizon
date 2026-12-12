//! World data a feature keeps outside blocks and structures (Create's `SavedData`: the railway
//! graph, trains, logistics networks): one NBT file per kind in the world's
//! `horizon-mod-data/create/`, read once when the world first asks for it and written back with
//! the world's own saves while it changed. Generalised from `contraptions::glue::Glues`, which
//! writes a text file on every change.
//!
//! ```ignore
//! #[derive(Default)]
//! struct Railways { graphs: Vec<Graph> }
//! impl SavedData for Railways {
//!     const FILE: &'static str = "railways.dat";
//!     fn load(nbt: &Compound) -> Self { /* ... */ }
//!     fn save(&self) -> Compound { /* ... */ }
//! }
//! static RAILWAYS: Saved<Railways> = Saved::new();
//! // On the server:
//! RAILWAYS.with(host, |r| r.graphs.len());
//! RAILWAYS.with_mut(host, |r| r.graphs.push(graph)); // marks it dirty
//! ```
//!
//! `lib.rs` writes every dirty `Saved` on `world_saved` and writes and forgets them all on
//! `server_stopping`, so the next world opened in the same session reads its own files.

use std::sync::Mutex;

use mod_api::{Compound, ServerHost};

/// Data kept in one file of the world.
pub trait SavedData: Default + Send + 'static {
    /// The file's name in `horizon-mod-data/create/` (`railways.dat`).
    const FILE: &'static str;
    /// Read from the file's root compound.
    fn load(nbt: &Compound) -> Self;
    /// The file's root compound.
    fn save(&self) -> Compound;
}

struct Slot<T> {
    data: T,
    dirty: bool,
}

/// One kind of world data, loaded on first use. Keep it in a `static`.
pub struct Saved<T: SavedData> {
    slot: Mutex<Option<Slot<T>>>,
}

/// What `lib.rs` writes and forgets for every `Saved` that was loaded.
trait Flush: Sync {
    fn flush(&self, host: &dyn ServerHost);
    fn close(&self, host: &dyn ServerHost);
}

static LOADED: Mutex<Vec<&'static dyn Flush>> = Mutex::new(Vec::new());

impl<T: SavedData> Default for Saved<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: SavedData> Saved<T> {
    pub const fn new() -> Self {
        Saved { slot: Mutex::new(None) }
    }

    fn path() -> Option<mod_api::ConfigPath> {
        mod_api::ConfigPath::new(T::FILE).ok()
    }

    fn slot<'a>(&'static self, host: &dyn ServerHost, guard: &'a mut Option<Slot<T>>) -> &'a mut Slot<T> {
        guard.get_or_insert_with(|| {
            LOADED.lock().unwrap().push(self);
            let data = Self::path()
                .and_then(|p| host.world_data_files().read(&p).ok())
                .and_then(|bytes| crate::nbt_file::read_compressed(&bytes).ok())
                .map(|nbt| T::load(&nbt))
                .unwrap_or_default();
            Slot { data, dirty: false }
        })
    }

    /// Reads the data (loading it from the world on first use).
    pub fn with<R>(&'static self, host: &dyn ServerHost, f: impl FnOnce(&T) -> R) -> R {
        let mut guard = self.slot.lock().unwrap();
        f(&self.slot(host, &mut guard).data)
    }

    /// Changes the data; it is written with the world's next save.
    pub fn with_mut<R>(&'static self, host: &dyn ServerHost, f: impl FnOnce(&mut T) -> R) -> R {
        let mut guard = self.slot.lock().unwrap();
        let slot = self.slot(host, &mut guard);
        slot.dirty = true;
        f(&mut slot.data)
    }

    /// Writes the data now when it changed.
    pub fn save_now(&'static self, host: &dyn ServerHost) {
        Flush::flush(self, host);
    }
}

impl<T: SavedData> Flush for Saved<T> {
    fn flush(&self, host: &dyn ServerHost) {
        let mut guard = self.slot.lock().unwrap();
        let Some(slot) = guard.as_mut().filter(|s| s.dirty) else {
            return;
        };
        let bytes = crate::nbt_file::write_compressed(&slot.data.save());
        if let Some(p) = Self::path()
            && host.world_data_files().write(&p, &bytes).is_ok()
        {
            slot.dirty = false;
        }
    }

    fn close(&self, host: &dyn ServerHost) {
        self.flush(host);
        *self.slot.lock().unwrap() = None;
    }
}

/// Writes every loaded `Saved` that changed (`world_saved`).
pub fn flush_all(host: &dyn ServerHost) {
    let loaded: Vec<_> = LOADED.lock().unwrap().clone();
    for s in loaded {
        s.flush(host);
    }
}

/// Writes and forgets every loaded `Saved` (`server_stopping`): the next world reads its own.
pub fn close_all(host: &dyn ServerHost) {
    let loaded: Vec<_> = std::mem::take(&mut *LOADED.lock().unwrap());
    for s in loaded {
        s.close(host);
    }
}
