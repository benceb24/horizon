//! What each of Create's fluid transport blocks is to a pipe network (`FluidTransportBehaviour`
//! and its `canHaveFlowToward`), and how a fluid pipe connects to what is around it
//! (`FluidPipeBlock.updateBlockState`, `canConnectTo`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{BlockState, Direction, Host, LevelRef, ServerHost};

use super::{DIRECTIONS, Pos, axis_of, dir_index, dir_name, offset, opposite, parse_dir};

/// A block with a `FluidTransportBehaviour`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transport {
    /// `canHaveFlowToward`, by `DIRECTIONS` index.
    pub open: [bool; 6],
    /// A pump's facing: it pushes out of its front and pulls in at its back.
    pub pump: Option<Direction>,
    /// `FluidPipeBlock.isPipe`: a fluid pipe (not encased), whose connections follow its
    /// neighbours.
    pub pipe: bool,
    /// A valve: `canPullFluidFrom` only while open.
    pub valve: Option<bool>,
    /// A smart pipe can reject incoming fluids by its filter.
    pub smart: bool,
}

impl Transport {
    pub fn open_at(&self, d: Direction) -> bool {
        self.open[dir_index(d)]
    }
    pub fn connections(&self) -> impl Iterator<Item = Direction> + '_ {
        DIRECTIONS.into_iter().filter(|d| self.open_at(*d))
    }
}

fn axis_open(axis: usize) -> [bool; 6] {
    DIRECTIONS.map(|d| axis_of(d) == axis)
}

fn axis_index(name: &str) -> Option<usize> {
    match name {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

/// The transport behaviour of block `id` with properties `prop`.
pub fn describe(id: &str, prop: &dyn Fn(&str) -> Option<String>) -> Option<Transport> {
    let flag = |k: &str| prop(k).as_deref() == Some("true");
    let base = Transport {
        open: [false; 6],
        pump: None,
        pipe: false,
        valve: None,
        smart: false,
    };
    Some(match id {
        "create:fluid_pipe" | "create:encased_fluid_pipe" => Transport {
            open: DIRECTIONS.map(|d| flag(dir_name(d))),
            pipe: id == "create:fluid_pipe",
            ..base
        },
        "create:glass_fluid_pipe" => Transport {
            open: axis_open(axis_index(&prop("axis")?)?),
            ..base
        },
        "create:smart_fluid_pipe" => {
            let axis = if prop("face").as_deref() == Some("wall") {
                1
            } else {
                axis_of(parse_dir(&prop("facing")?)?)
            };
            Transport {
                open: axis_open(axis),
                smart: true,
                ..base
            }
        }
        "create:fluid_valve" => {
            let facing = parse_dir(&prop("facing")?)?;
            let mut along_first = !flag("axis_along_first");
            let mut axis = 0;
            for a in 0..3 {
                if a == axis_of(facing) {
                    continue;
                }
                if !along_first {
                    along_first = true;
                    continue;
                }
                axis = a;
                break;
            }
            Transport {
                open: axis_open(axis),
                valve: Some(flag("enabled")),
                ..base
            }
        }
        "create:mechanical_pump" => {
            let facing = parse_dir(&prop("facing")?)?;
            Transport {
                open: axis_open(axis_of(facing)),
                pump: Some(facing),
                ..base
            }
        }
        _ => return None,
    })
}

type Parsed = Option<(String, HashMap<String, String>)>;

static STATES: Mutex<Option<HashMap<BlockState, Parsed>>> = Mutex::new(None);

/// A state's block id and properties, parsed once per state.
pub fn parse_state(host: &dyn Host, state: BlockState) -> Parsed {
    if let Some(p) = STATES.lock().unwrap().get_or_insert_default().get(&state) {
        return p.clone();
    }
    let parsed = host.block_state_string(state).map(|s| {
        let (id, props) = s.split_once('[').unwrap_or((s.as_str(), ""));
        let props = props
            .trim_end_matches(']')
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        (id.to_owned(), props)
    });
    STATES
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(state, parsed.clone());
    parsed
}

pub fn state_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Parsed {
    parse_state(host, level.block_state(host, pos)?)
}

/// `FluidPropagator.getPipe` and its behaviour's `canHaveFlowToward` for the block at `pos`.
pub fn transport_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Transport> {
    let (id, props) = state_at(host, level, pos)?;
    describe(&id, &|k| props.get(k).cloned())
}

/// `VanillaFluidTargets.canProvideFluidWithoutCapability`: cauldrons and full-able beehives.
pub fn vanilla_target(id: &str, props: &HashMap<String, String>) -> bool {
    props.contains_key("honey_level")
        || matches!(
            id,
            "minecraft:cauldron" | "minecraft:lava_cauldron" | "minecraft:water_cauldron"
        )
}

/// `FluidPropagator.hasFluidCapability`: a block entity there with a fluid handler on `side`.
pub fn has_fluid_capability(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    side: Direction,
) -> bool {
    host.block_entity(level, pos).is_some()
        && super::handler::at(host, level, pos, Some(side)).is_some()
}

/// `FluidPipeBlock.canConnectTo`: whether a pipe at the neighbour's `d.opposite()` side connects
/// to the neighbour at `npos`.
pub fn can_connect_to(host: &mut dyn ServerHost, level: LevelRef, npos: Pos, d: Direction) -> bool {
    if has_fluid_capability(host, level, npos, opposite(d)) {
        return true;
    }
    let Some((id, props)) = state_at(&*host, level, npos) else {
        return false;
    };
    if vanilla_target(&id, &props) {
        return true;
    }
    let Some(t) = describe(&id, &|k| props.get(k).cloned()) else {
        return false;
    };
    if t.pipe {
        // `canConnectTo`: a bracketed pipe joins only along its straight axis.
        let axis = crate::kinetics::geometry::Dir::from_offset(crate::fluids::dir_vec(d)).map(|d| d.axis());
        return axis.is_none_or(|a| crate::decoration::bracket::pipe_joins(&*host, level, npos, a));
    }
    t.open_at(opposite(d))
}

/// `FluidPipeBlock.updateBlockState`: each side connects to what it can; a pipe with one
/// connection opens the opposite end too; one with none keeps a straight pipe it was, else lies
/// along `preferred`. The new `north`...`down` values.
pub fn update_connections(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    before: [bool; 6],
    preferred: Direction,
) -> [bool; 6] {
    let mut open = [false; 6];
    for d in DIRECTIONS {
        open[dir_index(d)] = can_connect_to(host, level, offset(pos, d), d);
    }
    let connected: Vec<Direction> = DIRECTIONS
        .into_iter()
        .filter(|d| open[dir_index(*d)])
        .collect();
    if connected.len() > 1 {
        return open;
    }
    if let Some(d) = connected.first() {
        open[dir_index(opposite(*d))] = true;
        return open;
    }
    if before.iter().filter(|b| **b).count() == 2 {
        return before;
    }
    open[dir_index(preferred)] = true;
    open[dir_index(opposite(preferred))] = true;
    open
}

/// Sets a fluid pipe's connections at `pos` to what is around it; true when they changed.
pub fn refresh_pipe(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    let Some(t) = transport_at(&*host, level, pos) else {
        return false;
    };
    if !t.pipe || crate::decoration::bracket::pipe_frozen(&*host, level, pos) {
        return false;
    }
    let preferred = t.connections().next().unwrap_or(Direction::North);
    let open = update_connections(host, level, pos, t.open, preferred);
    if open == t.open {
        return false;
    }
    let Some((id, mut props)) = state_at(&*host, level, pos) else {
        return false;
    };
    for d in DIRECTIONS {
        props.insert(dir_name(d).to_owned(), open[dir_index(d)].to_string());
    }
    let mut keys: Vec<_> = props.into_iter().collect();
    keys.sort();
    let text = format!(
        "{id}[{}]",
        keys.iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let Some(state) = host.block_state_id(&text) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .is_ok()
}

/// `FluidPropagator.isOpenEnd`: the pipe at `pos` ends open on `side` (into the world, a
/// cauldron or a beehive), not into another pipe, a pump's axis, a solid face or a tank.
pub fn is_open_end(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Direction) -> bool {
    let npos = offset(pos, side);
    let Some((id, props)) = state_at(&*host, level, npos) else {
        return false;
    };
    if let Some(t) = describe(&id, &|k| props.get(k).cloned())
        && t.open_at(opposite(side))
    {
        return false;
    }
    if id == "create:mechanical_pump" {
        return false;
    }
    if vanilla_target(&id, &props) {
        return true;
    }
    if solid_face(&*host, level, npos, opposite(side)) && !fan_transparent(&id) {
        return false;
    }
    if has_fluid_capability(host, level, npos, opposite(side)) {
        return false;
    }
    replaceable(&*host, level, npos, &id) || props.contains_key("waterlogged")
}

/// `#create:fan_transparent`, near enough: bars, scaffolding, leaves, glass panes.
fn fan_transparent(id: &str) -> bool {
    id.contains("bars") || id.contains("scaffolding") || id.ends_with("leaves")
}

/// `Block.isFaceSturdy` near enough: the collision shape covers the face.
pub fn solid_face(host: &dyn Host, level: LevelRef, pos: Pos, face: Direction) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return true;
    };
    let boxes = level
        .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)
        .unwrap_or_default();
    let e = 1e-6;
    boxes.iter().any(|b| {
        let covers = |a: usize, c: usize| {
            b[a] <= e && b[a + 3] >= 1.0 - e && b[c] <= e && b[c + 3] >= 1.0 - e
        };
        match face {
            Direction::Down => b[1] <= e && covers(0, 2),
            Direction::Up => b[4] >= 1.0 - e && covers(0, 2),
            Direction::North => b[2] <= e && covers(0, 1),
            Direction::South => b[5] >= 1.0 - e && covers(0, 1),
            Direction::West => b[0] <= e && covers(1, 2),
            Direction::East => b[3] >= 1.0 - e && covers(1, 2),
        }
    })
}

/// `BlockState.canBeReplaced` near enough: air, fluids, and plants a fluid washes away.
pub fn replaceable(host: &dyn Host, level: LevelRef, pos: Pos, id: &str) -> bool {
    if matches!(
        id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:snow"
            | "minecraft:vine"
            | "minecraft:seagrass"
    ) {
        return true;
    }
    level.fluid_state(host, pos).is_some_and(|f| !f.is_empty())
        && level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
            .is_some_and(|s| !s.contains("waterlogged"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    /// `FluidValveBlock.getPipeAxis`: the first axis off the facing, or the second when the
    /// axis runs along the first coordinate.
    #[test]
    fn a_valve_carries_along_the_axis_its_state_names() {
        let open_axis = |facing: &str, along: &str| {
            let t = describe(
                "create:fluid_valve",
                &props(&[
                    ("facing", facing),
                    ("axis_along_first", along),
                    ("enabled", "true"),
                ]),
            )
            .unwrap();
            DIRECTIONS.into_iter().find(|d| t.open_at(*d)).map(axis_of)
        };
        assert_eq!(open_axis("north", "false"), Some(0));
        assert_eq!(open_axis("north", "true"), Some(1));
        assert_eq!(open_axis("up", "false"), Some(0));
        assert_eq!(open_axis("up", "true"), Some(2));
    }

    /// A smart pipe on a wall stands upright; on a floor it lies along its facing.
    #[test]
    fn a_smart_pipe_follows_its_face() {
        let wall = describe(
            "create:smart_fluid_pipe",
            &props(&[("face", "wall"), ("facing", "east")]),
        )
        .unwrap();
        assert!(wall.open_at(Direction::Up) && wall.open_at(Direction::Down));
        let floor = describe(
            "create:smart_fluid_pipe",
            &props(&[("face", "floor"), ("facing", "east")]),
        )
        .unwrap();
        assert!(floor.open_at(Direction::East) && !floor.open_at(Direction::Up));
    }
}

/// `FluidValveBlockEntity.pointer` (`LerpedFloat`, saved as `Pointer` `{Value, Target, Speed}`):
/// chases 1 while turning forwards, 0 otherwise, linearly at `clamp(|rpm| / 16 / 20, 0, 1)`.
/// Its value and whether it moved.
pub fn valve_pointer(nbt: &mut mod_api::Compound, speed: f32) -> (f32, bool) {
    use mod_api::Tag;
    let mut pointer = match nbt.get(&"Pointer".into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => mod_api::Compound::new(),
    };
    let value = crate::kinetics::world::get_f32(&pointer, "Value");
    let target: f32 = if speed > 0.0 { 1.0 } else { 0.0 };
    let step = (speed.abs() / 16.0 / 20.0).clamp(0.0, 1.0);
    let next = value + (target - value).clamp(-step, step);
    let moved = next != value || pointer.get(&"Target".into()).is_none()
        || crate::kinetics::world::get_f32(&pointer, "Target") != target;
    let f = crate::kinetics::world::f32_tag;
    pointer.insert("Value".into(), f(next));
    pointer.insert("Target".into(), f(target));
    pointer.insert("Speed".into(), f(step));
    nbt.insert("Pointer".into(), Tag::Compound(pointer));
    (next, moved)
}
