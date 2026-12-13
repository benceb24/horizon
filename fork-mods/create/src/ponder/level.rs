//! `PonderLevel`: the scene's blocks, read from Create's `ponder/<path>.nbt` structure and
//! restored when the scene starts over.

use std::collections::HashMap;

use mod_api::{BlockMetadata, BlockState, ClientHost, Compound, HostBlockStates, Identifier, PackType};

use super::selection::{Pos, Selection};
use crate::schematics::core::template::{Schematic, State};

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub state: State,
    /// The block entity's data (`None`: none written; a block entity still gets empty data).
    pub nbt: Option<Compound>,
}

#[derive(Clone, Debug)]
pub struct SceneLevel {
    pub size: [i32; 3],
    pub blocks: HashMap<Pos, Block>,
    original: HashMap<Pos, Block>,
    /// The structure's entities (`PonderLevel` spawns them): id and position.
    pub entities: Vec<(String, [f64; 3], Compound)>,
    /// Bumped on each change, so drawing can tell a still level.
    pub revision: u64,
    /// `blockBreakingProgressions`.
    pub breaking: HashMap<Pos, i32>,
}

impl SceneLevel {
    /// Reads `assets/create/ponder/<path>.nbt` from the client's resources.
    pub fn load(host: &dyn ClientHost, path: &str) -> Option<SceneLevel> {
        let id = Identifier::parse(&format!("create:ponder/{path}.nbt")).ok()?;
        let bytes = host.resource(PackType::ClientResources, &id)?;
        let schematic = Schematic::from_file(&bytes).ok()?;
        Some(SceneLevel::from_schematic(&schematic))
    }

    pub fn from_schematic(s: &Schematic) -> SceneLevel {
        let mut blocks = HashMap::new();
        for b in &s.blocks {
            let state = s.state_of(b).clone();
            if state.is_air() || state.name == "minecraft:structure_void" {
                continue;
            }
            blocks.insert(b.pos, Block { state, nbt: b.nbt.clone() });
        }
        crate::logistics::more::crafter_ct::update_scene(&mut blocks);
        let entities = s
            .entities
            .iter()
            .filter_map(|e| {
                let id = match e.nbt.get(&"id".into()) {
                    Some(mod_api::Tag::String(s)) => s.to_string_lossy(),
                    _ => return None,
                };
                Some((id, e.pos, e.nbt.clone()))
            })
            .collect();
        SceneLevel {
            size: s.size,
            original: blocks.clone(),
            blocks,
            entities,
            revision: 0,
            breaking: HashMap::new(),
        }
    }

    /// An empty level of `size` (for a scene whose structure is missing).
    pub fn empty(size: [i32; 3]) -> SceneLevel {
        SceneLevel {
            size,
            blocks: HashMap::new(),
            original: HashMap::new(),
            entities: Vec::new(),
            revision: 0,
            breaking: HashMap::new(),
        }
    }

    /// `restore`: the structure as it was read.
    pub fn restore(&mut self) {
        self.blocks = self.original.clone();
        self.breaking.clear();
        self.revision += 1;
    }

    /// `restoreBlocks`.
    pub fn restore_blocks(&mut self, sel: &Selection) {
        for p in sel.iter() {
            match self.original.get(&p) {
                Some(b) => {
                    self.blocks.insert(p, b.clone());
                }
                None => {
                    self.blocks.remove(&p);
                }
            }
        }
        self.revision += 1;
    }

    pub fn get(&self, p: Pos) -> Option<&Block> {
        self.blocks.get(&p)
    }

    pub fn state(&self, p: Pos) -> Option<&State> {
        self.blocks.get(&p).map(|b| &b.state)
    }

    pub fn is_air(&self, p: Pos) -> bool {
        !self.blocks.contains_key(&p)
    }

    pub fn name(&self, p: Pos) -> &str {
        self.blocks.get(&p).map(|b| b.state.name.as_str()).unwrap_or("minecraft:air")
    }

    /// `setBlock`: a new block drops the old block entity's data.
    pub fn set(&mut self, p: Pos, state: State) {
        if state.is_air() {
            self.blocks.remove(&p);
        } else {
            let keep = self.blocks.get(&p).filter(|b| b.state.name == state.name).and_then(|b| b.nbt.clone());
            self.blocks.insert(p, Block { state, nbt: keep });
        }
        self.revision += 1;
    }

    /// The block entity data at `p`, made if missing (`None` for air).
    pub fn nbt_mut(&mut self, p: Pos) -> Option<&mut Compound> {
        self.revision += 1;
        let b = self.blocks.get_mut(&p)?;
        Some(b.nbt.get_or_insert_with(Compound::new))
    }

    pub fn state_mut(&mut self, p: Pos) -> Option<&mut State> {
        self.revision += 1;
        self.blocks.get_mut(&p).map(|b| &mut b.state)
    }
}

/// The game's state for `state`. Java Create's scene files (1.21.1) leave out properties added
/// since (a belt's `waterlogged`) and the scenes set only the ones they mean, so properties
/// `state` doesn't name take the block's default and ones the block lacks are dropped.
pub fn state_id(host: &dyn ClientHost, state: &State) -> Option<BlockState> {
    if let Some(bs) = host.block_state_id(&state.to_command()) {
        return Some(bs);
    }
    let default = host.block_state_id(&state.name)?;
    let states = host.block_states();
    let def = states.definition(default.block())?;
    let mut full = State::new(state.name.clone());
    for prop in def {
        let ours = state.get(&prop.name).filter(|v| prop.values.iter().any(|x| x == v));
        let value = match ours {
            Some(v) => v.to_owned(),
            None => match BlockMetadata::property(&states, (&default).into(), &prop.name) {
                Ok(Some(v)) => v.to_owned(),
                _ => continue,
            },
        };
        full.properties.push((prop.name, value));
    }
    full.properties.sort();
    host.block_state_id(&full.to_command())
}
