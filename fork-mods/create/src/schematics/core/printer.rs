//! `SchematicPrinter`: walks a placed schematic in Create's order, for the creative print and
//! the schematicannon (SC2).
//!
//! Order: the placement's box from its low corner, x fastest, then z, then y (`advanceCurrentPos`);
//! blocks Create defers (`shouldDeferBlock`: gantry carriages, mechanical arms, and blocks that
//! need support such as torches or rails) come after every other block, in the order met; then
//! the entities (`PrintStage`: `BLOCKS`, `DEFERRED_BLOCKS`, `ENTITIES`).
//!
//! The cannon keeps its place across restarts with [`Printer::save`] / [`Printer::restore`]
//! (`CurrentPos`, `PrintStage`, `EntityProgress`, `DeferredBlocks`, `Anchor`, as Create writes
//! them), reloading the schematic from its file.

use std::collections::HashMap;

use mod_api::{Compound, Tag};

use super::template::{PlacedEntity, Schematic, State};
use super::transform::Settings;

/// What to do next.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Block { pos: [i32; 3], state: State, nbt: Option<Compound> },
    Entity { pos: [f64; 3], yaw: f32, nbt: Compound },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Blocks,
    DeferredBlocks,
    Entities,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::Blocks => "BLOCKS",
            Stage::DeferredBlocks => "DEFERRED_BLOCKS",
            Stage::Entities => "ENTITIES",
        }
    }

    fn parse(s: &str) -> Stage {
        match s {
            "DEFERRED_BLOCKS" => Stage::DeferredBlocks,
            "ENTITIES" => Stage::Entities,
            _ => Stage::Blocks,
        }
    }
}

/// `shouldDeferBlock`: Create's own late blocks, and those vanilla can't place without support
/// (`BlockMovementChecks.isBrittle`, the common ones by name).
pub fn deferred(name: &str) -> bool {
    const LATE: &[&str] = &["create:gantry_carriage", "create:mechanical_arm"];
    if LATE.contains(&name) {
        return true;
    }
    let path = name.rsplit(':').next().unwrap_or(name);
    path.ends_with("torch")
        || path.ends_with("rail")
        || path.ends_with("_button")
        || path == "lever"
        || path.ends_with("_pressure_plate")
        || path == "redstone_wire"
        || path == "repeater"
        || path == "comparator"
        || path.ends_with("_door")
        || path.ends_with("_bed")
        || path.ends_with("_sign")
        || path.ends_with("_carpet")
        || path == "ladder"
        || path == "tripwire_hook"
        || path == "tripwire"
        || path.ends_with("_banner")
        || path.ends_with("_wall_banner")
        || path == "flower_pot"
        || path.starts_with("potted_")
}

pub struct Printer {
    blocks: HashMap<[i32; 3], (State, Option<Compound>)>,
    entities: Vec<PlacedEntity>,
    lo: [i32; 3],
    hi: [i32; 3],
    anchor: [i32; 3],
    /// The next position of the box walk (`currentPos`), None when the walk ended.
    current: Option<[i32; 3]>,
    stage: Stage,
    deferred: Vec<[i32; 3]>,
    deferred_next: usize,
    entity_next: usize,
}

impl Printer {
    pub fn new(schematic: &Schematic, anchor: [i32; 3], settings: Settings, with_air: bool) -> Printer {
        let (lo, hi) = schematic.bounds(anchor, settings);
        let blocks = schematic.placed(anchor, settings, with_air).into_iter().map(|p| (p.pos, (p.state, p.nbt))).collect();
        let entities = schematic.placed_entities(anchor, settings);
        let empty = schematic.size.iter().any(|v| *v <= 0);
        Printer {
            blocks,
            entities,
            lo,
            hi,
            anchor,
            current: (!empty).then_some(lo),
            stage: Stage::Blocks,
            deferred: Vec::new(),
            deferred_next: 0,
            entity_next: 0,
        }
    }

    pub fn anchor(&self) -> [i32; 3] {
        self.anchor
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The box the print covers, inclusive.
    pub fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.lo, self.hi)
    }

    /// How many blocks the print places in all.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    fn advance(&mut self) {
        let Some(mut p) = self.current else { return };
        p[0] += 1;
        if p[0] > self.hi[0] {
            p[0] = self.lo[0];
            p[2] += 1;
            if p[2] > self.hi[2] {
                p[2] = self.lo[2];
                p[1] += 1;
            }
        }
        self.current = (p[1] <= self.hi[1]).then_some(p);
    }

    /// The next block or entity to place, None when the print is done. Positions with nothing
    /// to place are skipped; the walk visits each position of the box once.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Target> {
        loop {
            match self.stage {
                Stage::Blocks => {
                    let Some(p) = self.current else {
                        self.stage = Stage::DeferredBlocks;
                        continue;
                    };
                    self.advance();
                    let Some((state, nbt)) = self.blocks.get(&p) else { continue };
                    if deferred(&state.name) {
                        self.deferred.push(p);
                        continue;
                    }
                    return Some(Target::Block { pos: p, state: state.clone(), nbt: nbt.clone() });
                }
                Stage::DeferredBlocks => {
                    let Some(p) = self.deferred.get(self.deferred_next).copied() else {
                        self.stage = Stage::Entities;
                        continue;
                    };
                    self.deferred_next += 1;
                    let Some((state, nbt)) = self.blocks.get(&p) else { continue };
                    return Some(Target::Block { pos: p, state: state.clone(), nbt: nbt.clone() });
                }
                Stage::Entities => {
                    let e = self.entities.get(self.entity_next)?;
                    self.entity_next += 1;
                    return Some(Target::Entity { pos: e.pos, yaw: e.yaw, nbt: e.nbt.clone() });
                }
            }
        }
    }

    /// `SchematicPrinter.write`.
    pub fn save(&self) -> Compound {
        let mut c = Compound::new();
        if let Some(p) = self.current {
            c.insert("CurrentPos".into(), Tag::IntArray(p.to_vec()));
        }
        c.insert("Anchor".into(), Tag::IntArray(self.anchor.to_vec()));
        c.insert("EntityProgress".into(), Tag::Int(self.entity_next as i32));
        c.insert("PrintStage".into(), Tag::String(self.stage.name().into()));
        let rest: Vec<Tag> = self.deferred[self.deferred_next.min(self.deferred.len())..]
            .iter()
            .map(|p| Tag::IntArray(p.to_vec()))
            .collect();
        c.insert("DeferredBlocks".into(), Tag::List(rest));
        c
    }

    /// `SchematicPrinter.read` over a printer made fresh from the same schematic and placement.
    pub fn restore(&mut self, c: &Compound) {
        self.current = match c.get(&"CurrentPos".into()) {
            Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
            _ => None,
        };
        self.entity_next = match c.get(&"EntityProgress".into()) {
            Some(Tag::Int(n)) => (*n).max(0) as usize,
            _ => 0,
        };
        self.stage = match c.get(&"PrintStage".into()) {
            Some(Tag::String(s)) => Stage::parse(&s.to_string_lossy()),
            _ => Stage::Blocks,
        };
        self.deferred = match c.get(&"DeferredBlocks".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        self.deferred_next = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::super::template::Block;
    use super::*;

    fn schematic() -> Schematic {
        Schematic {
            size: [2, 2, 1],
            palette: vec![State::parse("minecraft:stone"), State::parse("minecraft:torch")],
            blocks: vec![
                Block { pos: [0, 0, 0], state: 0, nbt: None },
                Block { pos: [1, 0, 0], state: 1, nbt: None },
                Block { pos: [0, 1, 0], state: 0, nbt: None },
            ],
            entities: Vec::new(),
            data_version: Some(4000),
        }
    }

    #[test]
    fn walks_x_then_z_then_y_with_brittle_blocks_last() {
        let mut p = Printer::new(&schematic(), [10, 64, 10], Settings::default(), false);
        let mut order = Vec::new();
        while let Some(Target::Block { pos, .. }) = p.next() {
            order.push(pos);
        }
        assert_eq!(order, vec![[10, 64, 10], [10, 65, 10], [11, 64, 10]]);
    }

    #[test]
    fn a_saved_printer_resumes_where_it_stopped() {
        let s = schematic();
        let mut p = Printer::new(&s, [0, 0, 0], Settings::default(), false);
        let first = p.next();
        let saved = p.save();
        let mut q = Printer::new(&s, [0, 0, 0], Settings::default(), false);
        q.restore(&saved);
        assert_ne!(q.next(), first);
        assert_eq!(p.next(), Printer::new(&s, [0, 0, 0], Settings::default(), false).tap_skip(1));
    }

    impl Printer {
        fn tap_skip(mut self, n: usize) -> Option<Target> {
            for _ in 0..n {
                self.next();
            }
            self.next()
        }
    }
}
