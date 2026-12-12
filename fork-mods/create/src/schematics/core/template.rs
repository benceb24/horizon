//! The schematic data model: a structure template as vanilla's `StructureTemplate` saves it
//! (`size`, `palette` or `palettes`, `blocks`, `entities`, `DataVersion`), read from and written
//! to the gzip NBT files Java Create and vanilla's structure blocks write.
//!
//! The schematicannon (SC2) prints from this too: [`Schematic::placed`] gives every block where
//! a placement puts it (see [`super::transform`] for the rotation, mirror and anchor rules).

use mod_api::{Compound, Tag};

use super::transform::{Placement, Settings};

/// One block state of a palette: its block id and properties, sorted by name (the order
/// `/setblock` writes them in).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct State {
    pub name: String,
    pub properties: Vec<(String, String)>,
}

impl State {
    pub fn new(name: impl Into<String>) -> State {
        State { name: name.into(), properties: Vec::new() }
    }

    /// Parses `minecraft:oak_stairs[facing=east,half=bottom]` (`block_state_string`'s form).
    pub fn parse(s: &str) -> State {
        let (name, rest) = match s.split_once('[') {
            Some((n, r)) => (n, r.trim_end_matches(']')),
            None => (s, ""),
        };
        let mut properties: Vec<(String, String)> = rest
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
            .collect();
        properties.sort();
        let name = if name.contains(':') { name.to_owned() } else { format!("minecraft:{name}") };
        State { name, properties }
    }

    /// The `/setblock` form, as `block_state_id` reads it.
    pub fn to_command(&self) -> String {
        if self.properties.is_empty() {
            return self.name.clone();
        }
        let props: Vec<String> = self.properties.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{}[{}]", self.name, props.join(","))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.properties.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        if let Some(p) = self.properties.iter_mut().find(|(k, _)| k == key) {
            p.1 = value.into();
        }
    }

    pub fn is_air(&self) -> bool {
        matches!(self.name.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
    }

    /// `NbtUtils.readBlockState`'s input: `{id, properties}` in 26.3 files, `{Name, Properties}`
    /// in older ones (Java Create's 1.21.1 files). Either is read.
    pub fn from_nbt(c: &Compound) -> State {
        let name = string(c, "id").or_else(|| string(c, "Name")).unwrap_or_else(|| "minecraft:air".into());
        let mut properties = Vec::new();
        let props = c.get(&"properties".into()).or_else(|| c.get(&"Properties".into()));
        if let Some(Tag::Compound(p)) = props {
            for (k, v) in p {
                if let Tag::String(v) = v {
                    properties.push((k.to_string_lossy(), v.to_string_lossy()));
                }
            }
        }
        properties.sort();
        State { name, properties }
    }

    /// `NbtUtils.writeBlockState` (26.3: `{id, properties}`).
    pub fn to_nbt(&self) -> Compound {
        self.to_nbt_keys("id", "properties")
    }

    /// The pre-26.3 form `{Name, Properties}`, which the datafixer expects for older versions.
    pub fn to_legacy_nbt(&self) -> Compound {
        self.to_nbt_keys("Name", "Properties")
    }

    fn to_nbt_keys(&self, name: &str, properties: &str) -> Compound {
        let mut c = Compound::new();
        c.insert(name.into(), Tag::String(self.name.as_str().into()));
        if !self.properties.is_empty() {
            let mut p = Compound::new();
            for (k, v) in &self.properties {
                p.insert(k.as_str().into(), Tag::String(v.as_str().into()));
            }
            c.insert(properties.into(), Tag::Compound(p));
        }
        c
    }
}

/// A block of the template (`StructureBlockInfo`): where it is in the template, its palette
/// index and its block entity data (without a position).
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub pos: [i32; 3],
    pub state: usize,
    pub nbt: Option<Compound>,
}

/// An entity of the template (`StructureEntityInfo`): exact and block position in the
/// template, and its saved data.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub pos: [f64; 3],
    pub block_pos: [i32; 3],
    pub nbt: Compound,
}

/// A loaded schematic (`StructureTemplate`). Vanilla keeps one palette per variant
/// (`palettes`); a schematic has one, and only the first is used, as Create's printer does
/// with its fixed placement settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schematic {
    pub size: [i32; 3],
    pub palette: Vec<State>,
    pub blocks: Vec<Block>,
    pub entities: Vec<Entity>,
    /// `DataVersion` the file was written at (None in very old files).
    pub data_version: Option<i32>,
}

/// A block where a placement puts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub pos: [i32; 3],
    pub state: State,
    pub nbt: Option<Compound>,
}

/// An entity where a placement puts it: position and yaw after the transform.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedEntity {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub nbt: Compound,
}

fn string(c: &Compound, k: &str) -> Option<String> {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn ints(t: Option<&Tag>) -> Option<[i32; 3]> {
    match t? {
        Tag::List(l) if l.len() == 3 => {
            let mut out = [0; 3];
            for (i, v) in l.iter().enumerate() {
                out[i] = match v {
                    Tag::Int(n) => *n,
                    _ => return None,
                };
            }
            Some(out)
        }
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn doubles(t: Option<&Tag>) -> Option<[f64; 3]> {
    match t? {
        Tag::List(l) if l.len() == 3 => {
            let mut out = [0.0; 3];
            for (i, v) in l.iter().enumerate() {
                out[i] = match v {
                    Tag::Double(b) => f64::from_bits(*b),
                    _ => return None,
                };
            }
            Some(out)
        }
        _ => None,
    }
}

pub fn int_list(v: [i32; 3]) -> Tag {
    Tag::List(v.iter().map(|n| Tag::Int(*n)).collect())
}

pub fn double_list(v: [f64; 3]) -> Tag {
    Tag::List(v.iter().map(|n| Tag::Double(n.to_bits())).collect())
}

/// Why a file is not a schematic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    File(crate::nbt_file::Error),
    /// No `size`, or a palette index past the palette.
    Shape(&'static str),
}

impl Schematic {
    /// Reads a schematic file's bytes (gzip NBT).
    pub fn from_file(bytes: &[u8]) -> Result<Schematic, LoadError> {
        let root = crate::nbt_file::read_compressed(bytes).map_err(LoadError::File)?;
        Schematic::from_nbt(&root)
    }

    /// `StructureTemplate.load`.
    pub fn from_nbt(root: &Compound) -> Result<Schematic, LoadError> {
        let size = ints(root.get(&"size".into())).ok_or(LoadError::Shape("no size"))?;
        let palette_tag = match (root.get(&"palettes".into()), root.get(&"palette".into())) {
            (Some(Tag::List(ps)), _) => ps.first().cloned(),
            (_, Some(p)) => Some(p.clone()),
            _ => None,
        };
        let palette: Vec<State> = match palette_tag {
            Some(Tag::List(l)) => l
                .iter()
                .map(|t| match t {
                    Tag::Compound(c) => State::from_nbt(c),
                    _ => State::new("minecraft:air"),
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut blocks = Vec::new();
        if let Some(Tag::List(l)) = root.get(&"blocks".into()) {
            for t in l {
                let Tag::Compound(c) = t else { continue };
                let Some(pos) = ints(c.get(&"pos".into())) else { continue };
                let state = match c.get(&"state".into()) {
                    Some(Tag::Int(i)) => *i as usize,
                    _ => continue,
                };
                if state >= palette.len() {
                    return Err(LoadError::Shape("palette index past the palette"));
                }
                let nbt = match c.get(&"nbt".into()) {
                    Some(Tag::Compound(n)) => Some(n.clone()),
                    _ => None,
                };
                blocks.push(Block { pos, state, nbt });
            }
        }
        // `buildInfoList`: full blocks, then the others, then block entities, each by y, x, z.
        let mut entities = Vec::new();
        if let Some(Tag::List(l)) = root.get(&"entities".into()) {
            for t in l {
                let Tag::Compound(c) = t else { continue };
                let Some(pos) = doubles(c.get(&"pos".into())) else { continue };
                let block_pos = ints(c.get(&"blockPos".into()))
                    .unwrap_or([pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32]);
                let Some(Tag::Compound(nbt)) = c.get(&"nbt".into()) else { continue };
                entities.push(Entity { pos, block_pos, nbt: nbt.clone() });
            }
        }
        let data_version = match root.get(&"DataVersion".into()) {
            Some(Tag::Int(v)) => Some(*v),
            _ => None,
        };
        Ok(Schematic { size, palette, blocks, entities, data_version })
    }

    /// `StructureTemplate.save` (one palette).
    pub fn to_nbt(&self) -> Compound {
        let mut root = Compound::new();
        let blocks = self
            .blocks
            .iter()
            .map(|b| {
                let mut c = Compound::new();
                c.insert("pos".into(), int_list(b.pos));
                c.insert("state".into(), Tag::Int(b.state as i32));
                if let Some(n) = &b.nbt {
                    c.insert("nbt".into(), Tag::Compound(n.clone()));
                }
                Tag::Compound(c)
            })
            .collect();
        root.insert("blocks".into(), Tag::List(blocks));
        root.insert(
            "palette".into(),
            Tag::List(self.palette.iter().map(|s| Tag::Compound(s.to_nbt())).collect()),
        );
        let entities = self
            .entities
            .iter()
            .map(|e| {
                let mut c = Compound::new();
                c.insert("pos".into(), double_list(e.pos));
                c.insert("blockPos".into(), int_list(e.block_pos));
                c.insert("nbt".into(), Tag::Compound(e.nbt.clone()));
                Tag::Compound(c)
            })
            .collect();
        root.insert("entities".into(), Tag::List(entities));
        root.insert("size".into(), int_list(self.size));
        if let Some(v) = self.data_version {
            root.insert("DataVersion".into(), Tag::Int(v));
        }
        root
    }

    pub fn to_file(&self) -> Vec<u8> {
        crate::nbt_file::write_compressed(&self.to_nbt())
    }

    /// The state of a block.
    pub fn state_of(&self, b: &Block) -> &State {
        &self.palette[b.state]
    }

    /// `SchematicAndQuillItem.replaceStructureVoidWithAir`.
    pub fn replace_structure_void_with_air(&mut self) {
        for s in &mut self.palette {
            if s.name == "minecraft:structure_void" {
                s.name = "minecraft:air".into();
                s.properties.clear();
            }
        }
    }

    /// Every block where `settings` put it with the template's origin at `anchor`
    /// (`StructureTemplate.placeInWorld` without processors), states mirrored then turned.
    /// Air and structure void are left out unless `with_air`.
    pub fn placed(&self, anchor: [i32; 3], settings: Settings, with_air: bool) -> Vec<Placed> {
        let p = Placement::new(anchor, settings);
        let mut cache: Vec<Option<State>> = vec![None; self.palette.len()];
        let mut out = Vec::with_capacity(self.blocks.len());
        for b in &self.blocks {
            let raw = &self.palette[b.state];
            if raw.name == "minecraft:structure_void" || (!with_air && raw.is_air()) {
                continue;
            }
            let state = cache[b.state].get_or_insert_with(|| super::transform::transform_state(raw, settings)).clone();
            out.push(Placed { pos: p.world(b.pos), state, nbt: b.nbt.clone() });
        }
        out
    }

    /// Every entity where `settings` put it with the origin at `anchor`
    /// (`StructureTemplate.placeEntities`).
    pub fn placed_entities(&self, anchor: [i32; 3], settings: Settings) -> Vec<PlacedEntity> {
        let p = Placement::new(anchor, settings);
        self.entities
            .iter()
            .map(|e| {
                let yaw = match e.nbt.get(&"Rotation".into()) {
                    Some(Tag::List(l)) => match l.first() {
                        Some(Tag::Float(b)) => f32::from_bits(*b),
                        _ => 0.0,
                    },
                    _ => 0.0,
                };
                PlacedEntity { pos: p.world_vec(e.pos), yaw: super::transform::transform_yaw(yaw, settings), nbt: e.nbt.clone() }
            })
            .collect()
    }

    /// The box the placement covers, world coordinates, inclusive (`getBoundingBox`).
    pub fn bounds(&self, anchor: [i32; 3], settings: Settings) -> ([i32; 3], [i32; 3]) {
        let p = Placement::new(anchor, settings);
        let a = p.world([0, 0, 0]);
        let b = p.world([self.size[0] - 1, self.size[1] - 1, self.size[2] - 1]);
        ([0, 1, 2].map(|i| a[i].min(b[i])), [0, 1, 2].map(|i| a[i].max(b[i])))
    }

    /// How many blocks are not air.
    pub fn solid_count(&self) -> usize {
        self.blocks.iter().filter(|b| !self.palette[b.state].is_air()).count()
    }
}

/// `StructureTemplate.fillFromWorld`'s block order: full blocks, then the others, then those
/// with a block entity, each sorted by y, x, z; the palette in first-seen order of that list.
pub struct Builder {
    full: Vec<([i32; 3], State, Option<Compound>)>,
    other: Vec<([i32; 3], State, Option<Compound>)>,
    entities: Vec<([i32; 3], State, Option<Compound>)>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder { full: Vec::new(), other: Vec::new(), entities: Vec::new() }
    }

    /// A block at `pos` in the template; `full` is `isSolidRender || isCollisionShapeFullBlock`.
    pub fn add(&mut self, pos: [i32; 3], state: State, nbt: Option<Compound>, full: bool) {
        if nbt.is_some() {
            self.entities.push((pos, state, nbt));
        } else if full {
            self.full.push((pos, state, None));
        } else {
            self.other.push((pos, state, None));
        }
    }

    pub fn finish(mut self, size: [i32; 3], entities: Vec<Entity>, data_version: i32) -> Schematic {
        let key = |p: &[i32; 3]| (p[1], p[0], p[2]);
        self.full.sort_by_key(|b| key(&b.0));
        self.other.sort_by_key(|b| key(&b.0));
        self.entities.sort_by_key(|b| key(&b.0));
        let mut palette: Vec<State> = Vec::new();
        let mut index: std::collections::HashMap<State, usize> = std::collections::HashMap::new();
        let mut blocks = Vec::new();
        for (pos, state, nbt) in self.full.into_iter().chain(self.other).chain(self.entities) {
            let i = match index.get(&state) {
                Some(i) => *i,
                None => {
                    index.insert(state.clone(), palette.len());
                    palette.push(state);
                    palette.len() - 1
                }
            };
            blocks.push(Block { pos, state: i, nbt });
        }
        Schematic { size, palette, blocks, entities, data_version: Some(data_version) }
    }
}

impl Default for Builder {
    fn default() -> Self {
        Builder::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematics::core::transform::{Mirror, Rotation};

    fn sample() -> Schematic {
        let mut b = Builder::new();
        b.add([0, 0, 0], State::parse("minecraft:stone"), None, true);
        b.add([1, 0, 0], State::parse("minecraft:oak_stairs[facing=east,half=bottom,shape=straight,waterlogged=false]"), None, false);
        let mut chest = Compound::new();
        chest.insert("id".into(), Tag::String("minecraft:chest".into()));
        b.add([0, 1, 1], State::parse("minecraft:chest[facing=north,type=single,waterlogged=false]"), Some(chest), false);
        b.finish([2, 2, 2], Vec::new(), 4000)
    }

    #[test]
    fn file_round_trip_keeps_everything() {
        let s = sample();
        let back = Schematic::from_file(&s.to_file()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn palette_follows_vanilla_order() {
        let s = sample();
        let names: Vec<&str> = s.palette.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["minecraft:stone", "minecraft:oak_stairs", "minecraft:chest"]);
    }

    #[test]
    fn rotated_placement_turns_positions_and_states() {
        let s = sample();
        let settings = Settings { rotation: Rotation::Clockwise90, mirror: Mirror::None };
        let placed = s.placed([10, 64, 10], settings, false);
        // (x, z) -> (-z, x) about the origin, then the anchor.
        let stairs = placed.iter().find(|p| p.state.name == "minecraft:oak_stairs").unwrap();
        assert_eq!(stairs.pos, [10, 64, 11]);
        assert_eq!(stairs.state.get("facing"), Some("south"));
        let chest = placed.iter().find(|p| p.state.name == "minecraft:chest").unwrap();
        assert_eq!(chest.pos, [9, 65, 10]);
        assert_eq!(chest.state.get("facing"), Some("east"));
        assert!(chest.nbt.is_some());
    }

    /// Files written by Java Create (its ponder scenes) and vanilla (structure files) load and
    /// write back unchanged: `SC1_NBT_DIR=<folder> cargo test -- --ignored files_on_disk`.
    #[test]
    #[ignore = "needs SC1_NBT_DIR with .nbt files (Mojang/Create data, not in the repo)"]
    fn files_on_disk_load_and_round_trip() {
        let dir = std::env::var("SC1_NBT_DIR").expect("SC1_NBT_DIR");
        let mut stack = vec![std::path::PathBuf::from(dir)];
        let mut n = 0;
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("nbt") {
                    continue;
                }
                let bytes = std::fs::read(&p).unwrap();
                let s = Schematic::from_file(&bytes).unwrap_or_else(|e| panic!("{}: {e:?}", p.display()));
                assert!(s.size.iter().all(|v| *v > 0), "{}", p.display());
                assert!(!s.palette.is_empty(), "{}", p.display());
                // Every sample has blocks: a palette read as all air means a key was missed.
                assert!(s.palette.iter().any(|st| !st.is_air()), "{}: palette read as air", p.display());
                let again = Schematic::from_file(&s.to_file()).unwrap();
                assert_eq!(again, s, "{}", p.display());
                n += 1;
            }
        }
        assert!(n > 0);
        eprintln!("{n} files loaded");
    }
}
