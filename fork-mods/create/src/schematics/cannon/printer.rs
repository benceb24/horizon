//! `SchematicPrinter` as the schematicannon drives it: the schematic placed in a virtual level
//! (`SchematicLevel`) relative to its anchor, and a walk over every position of its box.
//!
//! Unlike the creative print's walk ([`crate::schematics::core::printer`]) this one visits the
//! air of the box too: with "replace with empty" the cannon clears what stands there. Order:
//! x fastest, then z, then y (`tryAdvanceCurrentPos`); blocks `shouldDeferBlock` names go after
//! the rest (`DEFERRED_BLOCKS`), entities last (`ENTITIES`, each at its block position).
//!
//! Positions here are relative to the anchor, as Create's `currentPos` is. The walk lives in
//! memory only: Create's server reloads the schematic (and starts the walk again) after a
//! restart, so blocks already placed are found equal and skipped.

use std::collections::{HashMap, VecDeque};

use mod_api::{Compound, Tag};

use crate::schematics::core::template::{PlacedEntity, Schematic, State};
use crate::schematics::core::transform::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Blocks,
    DeferredBlocks,
    Entities,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Blocks => "BLOCKS",
            Stage::DeferredBlocks => "DEFERRED_BLOCKS",
            Stage::Entities => "ENTITIES",
        }
    }
}

pub struct CannonPrinter {
    pub anchor: [i32; 3],
    /// The placed blocks, relative to the anchor (air left out).
    blocks: HashMap<[i32; 3], (State, Option<Compound>)>,
    /// The placed entities, in world coordinates.
    pub entities: Vec<PlacedEntity>,
    /// The box, relative to the anchor, inclusive.
    pub lo: [i32; 3],
    pub hi: [i32; 3],
    pub current: [i32; 3],
    pub stage: Stage,
    deferred: VecDeque<[i32; 3]>,
    pub entity_index: i32,
    started: bool,
}

/// `BlockHelper.setZeroAge`: a state with an `age` property at 0.
pub fn zero_age(mut s: State) -> State {
    if s.get("age").is_some() {
        s.set("age", "0");
    }
    s
}

/// `shouldDeferBlock`: gantry carriages, mechanical arms, brittle blocks.
pub fn deferred(name: &str) -> bool {
    crate::schematics::core::printer::deferred(name)
}

impl CannonPrinter {
    /// `loadSchematic`: the schematic placed at its anchor; the walk before its first position.
    pub fn new(schematic: &Schematic, anchor: [i32; 3], settings: Settings) -> CannonPrinter {
        let (lo, hi) = schematic.bounds([0, 0, 0], settings);
        let mut lo = lo;
        let mut hi = hi;
        // `SchematicLevel`'s bounds start at the origin.
        for i in 0..3 {
            lo[i] = lo[i].min(0);
            hi[i] = hi[i].max(0);
        }
        let blocks = schematic
            .placed([0, 0, 0], settings, false)
            .into_iter()
            .map(|p| (p.pos, (p.state, p.nbt)))
            .collect();
        let entities = schematic.placed_entities(anchor, settings);
        CannonPrinter {
            anchor,
            blocks,
            entities,
            lo,
            hi,
            current: [lo[0] - 1, lo[1], lo[2]],
            stage: Stage::Blocks,
            deferred: VecDeque::new(),
            entity_index: -1,
            started: false,
        }
    }

    /// `isWorldEmpty`.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    fn inside(&self, p: [i32; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.lo[i] && p[i] <= self.hi[i])
    }

    /// The block the schematic has at `rel` (air where it has none), its age at 0.
    pub fn state_at(&self, rel: [i32; 3]) -> (State, Option<&Compound>) {
        match self.blocks.get(&rel) {
            Some((s, nbt)) => (zero_age(s.clone()), nbt.as_ref()),
            None => (State::new("minecraft:air"), None),
        }
    }

    /// The world position of the walk (`getCurrentTarget`), once it started.
    pub fn target(&self) -> Option<[i32; 3]> {
        self.started.then(|| [0, 1, 2].map(|i| self.anchor[i] + self.current[i]))
    }

    /// Every placed block, in world coordinates (`getAllPositions` offset by the anchor).
    pub fn positions(&self) -> impl Iterator<Item = ([i32; 3], &State, Option<&Compound>)> + '_ {
        self.blocks
            .iter()
            .map(|(p, (s, n))| ([0, 1, 2].map(|i| self.anchor[i] + p[i]), s, n.as_ref()))
    }

    /// `tryAdvanceCurrentPos`: one step east, wrapping in z then y. True when the new position
    /// is deferred; leaves the stage at `DEFERRED_BLOCKS` past the top.
    fn try_advance(&mut self) -> bool {
        let mut p = self.current;
        p[0] += 1;
        if p[0] > self.hi[0] {
            p[0] = self.lo[0];
            p[2] += 1;
        }
        if p[2] > self.hi[2] {
            p[2] = self.lo[2];
            p[1] += 1;
        }
        self.current = p;
        if p[1] > self.hi[1] {
            self.stage = Stage::DeferredBlocks;
            return false;
        }
        self.blocks.get(&p).is_some_and(|(s, _)| deferred(&s.name))
    }

    /// `advanceCurrentPos`: the next position to handle; false when the walk is done.
    pub fn advance(&mut self) -> bool {
        self.started = true;
        loop {
            if self.stage == Stage::Blocks {
                while self.try_advance() {
                    self.deferred.push_back(self.current);
                }
            }
            if self.stage == Stage::DeferredBlocks {
                match self.deferred.pop_front() {
                    None => self.stage = Stage::Entities,
                    Some(p) => self.current = p,
                }
            }
            if self.stage == Stage::Entities {
                if self.entity_index + 1 >= self.entities.len() as i32 {
                    return false;
                }
                self.entity_index += 1;
                let e = &self.entities[self.entity_index as usize];
                let bp = e.pos.map(|v| v.floor() as i32);
                self.current = [0, 1, 2].map(|i| bp[i] - self.anchor[i]);
            }
            if self.inside(self.current) {
                return true;
            }
        }
    }

    /// The entity of the walk's current step (stage `ENTITIES`).
    pub fn current_entity(&self) -> Option<&PlacedEntity> {
        (self.stage == Stage::Entities).then(|| self.entities.get(self.entity_index as usize)).flatten()
    }

    /// `SchematicPrinter.write`, for clients (they aim the cannon with it) and saves.
    pub fn write(&self) -> Compound {
        let mut c = Compound::new();
        if self.started {
            c.insert("CurrentPos".into(), Tag::IntArray(self.current.to_vec()));
        }
        c.insert("Anchor".into(), Tag::IntArray(self.anchor.to_vec()));
        c.insert("EntityProgress".into(), Tag::Int(self.entity_index));
        c.insert("PrintStage".into(), Tag::String(self.stage.name().into()));
        let deferred = self
            .deferred
            .iter()
            .map(|p| {
                let mut d = Compound::new();
                d.insert("Pos".into(), Tag::IntArray(p.to_vec()));
                Tag::Compound(d)
            })
            .collect();
        c.insert("DeferredBlocks".into(), Tag::List(deferred));
        c
    }
}

/// The printer data of a schematicannon as clients read it: the world target, when a
/// schematic is loaded and the walk started (`getCurrentTarget` on the client).
pub fn client_target(printer: &Compound) -> Option<[i32; 3]> {
    let three = |k: &str| match printer.get(&k.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    };
    let anchor = three("Anchor")?;
    let current = three("CurrentPos")?;
    Some([0, 1, 2].map(|i| anchor[i] + current[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematics::core::template::Block;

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
    fn the_walk_visits_air_too_and_defers_torches() {
        let mut p = CannonPrinter::new(&schematic(), [10, 64, 10], Settings::default());
        let mut order = Vec::new();
        while p.advance() {
            order.push(p.target().unwrap());
        }
        // (11,64,10) is the torch: deferred to the end; (11,65,10) is air, still visited.
        assert_eq!(order, vec![[10, 64, 10], [10, 65, 10], [11, 65, 10], [11, 64, 10]]);
    }
}
