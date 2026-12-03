//! Super glue (`SuperGlueEntity`): a box of blocks that move together. Create keeps each glued
//! area as an entity; the port keeps them in the level's mod data (see `Glues`), made by the
//! super glue item's two clicks.

use std::collections::HashMap;
use std::sync::Mutex;

/// One glued area, both corners inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glue {
    pub lo: [i32; 3],
    pub hi: [i32; 3],
}

impl Glue {
    pub fn new(a: [i32; 3], b: [i32; 3]) -> Glue {
        Glue {
            lo: [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])],
            hi: [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])],
        }
    }

    pub fn contains(&self, p: [i32; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.lo[i] && p[i] <= self.hi[i])
    }

    /// `SuperGlueEntity.isGlued`: both blocks lie in the area.
    pub fn joins(&self, a: [i32; 3], b: [i32; 3]) -> bool {
        self.contains(a) && self.contains(b)
    }
}

/// The glued areas of every level, by dimension.
#[derive(Default)]
pub struct Glues(pub Mutex<HashMap<String, Vec<Glue>>>);

impl Glues {
    pub fn of(&self, dimension: &str) -> Vec<Glue> {
        self.0
            .lock()
            .unwrap()
            .get(dimension)
            .cloned()
            .unwrap_or_default()
    }

    pub fn add(&self, dimension: &str, glue: Glue) {
        self.0
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .push(glue);
    }
}
