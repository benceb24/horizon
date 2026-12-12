//! Where a schematic's blocks go (`StructurePlaceSettings` with Create's fixed pivot at the
//! origin, `StructureTemplate.calculateRelativePosition`, `transform`), and how a block state is
//! mirrored then turned on the way (`BlockState.mirror(mirror).rotate(rotation)`).
//!
//! A placement is an anchor (`SCHEMATIC_ANCHOR`: where the template's origin lands), a
//! [`Rotation`] about the origin and a [`Mirror`] applied first, as `SchematicItem.getSettings`
//! reads them from the schematic item. The schematicannon (SC2) uses the same three values.
//!
//! The engine has no call that turns an arbitrary block state, so the state rules are ported
//! here by property, after the vanilla and Create block classes that own them: directions
//! (`facing`, `horizontal_facing`), axes, `rotation` (signs, banners, skulls), the four sides
//! of fences, panes, walls and wires, rail and stair shapes, door hinges, chest halves,
//! `orientation` (jigsaw, crafter) and Create's `axis_along_first`.

use super::template::State;

/// `Rotation`, in Java's ordinal order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Rotation {
    #[default]
    None,
    Clockwise90,
    Clockwise180,
    Counterclockwise90,
}

/// `Mirror`, in Java's ordinal order. `LeftRight` flips z, `FrontBack` flips x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Mirror {
    #[default]
    None,
    LeftRight,
    FrontBack,
}

impl Rotation {
    pub const ALL: [Rotation; 4] = [Rotation::None, Rotation::Clockwise90, Rotation::Clockwise180, Rotation::Counterclockwise90];

    pub fn ordinal(self) -> usize {
        self as usize
    }

    pub fn from_ordinal(i: usize) -> Rotation {
        Rotation::ALL[i % 4]
    }

    /// The serialized name (`StringRepresentable`), as the item component keeps it.
    pub fn name(self) -> &'static str {
        match self {
            Rotation::None => "none",
            Rotation::Clockwise90 => "clockwise_90",
            Rotation::Clockwise180 => "180",
            Rotation::Counterclockwise90 => "counterclockwise_90",
        }
    }

    pub fn parse(s: &str) -> Rotation {
        match s {
            "clockwise_90" => Rotation::Clockwise90,
            "180" | "clockwise_180" => Rotation::Clockwise180,
            "counterclockwise_90" => Rotation::Counterclockwise90,
            _ => Rotation::None,
        }
    }

    /// Clockwise quarter turns.
    fn quarters(self) -> i32 {
        match self {
            Rotation::None => 0,
            Rotation::Clockwise90 => 1,
            Rotation::Clockwise180 => 2,
            Rotation::Counterclockwise90 => 3,
        }
    }

    /// `Rotation.rotate(Direction)`: turns a horizontal direction, keeps up and down.
    pub fn rotate_dir(self, d: &str) -> String {
        const ORDER: [&str; 4] = ["north", "east", "south", "west"];
        match ORDER.iter().position(|o| *o == d) {
            Some(i) => ORDER[(i + self.quarters() as usize) % 4].to_owned(),
            None => d.to_owned(),
        }
    }

    /// `Rotation.rotate(int, int)`: a 16-step rotation.
    pub fn rotate_16(self, r: i32) -> i32 {
        (r + self.quarters() * 4).rem_euclid(16)
    }
}

impl Mirror {
    pub const ALL: [Mirror; 3] = [Mirror::None, Mirror::LeftRight, Mirror::FrontBack];

    pub fn ordinal(self) -> usize {
        self as usize
    }

    pub fn from_ordinal(i: usize) -> Mirror {
        Mirror::ALL[i % 3]
    }

    pub fn name(self) -> &'static str {
        match self {
            Mirror::None => "none",
            Mirror::LeftRight => "left_right",
            Mirror::FrontBack => "front_back",
        }
    }

    pub fn parse(s: &str) -> Mirror {
        match s {
            "left_right" => Mirror::LeftRight,
            "front_back" => Mirror::FrontBack,
            _ => Mirror::None,
        }
    }

    /// `Mirror.mirror(Direction)`.
    pub fn mirror_dir(self, d: &str) -> String {
        match (self, d) {
            (Mirror::LeftRight, "north") => "south",
            (Mirror::LeftRight, "south") => "north",
            (Mirror::FrontBack, "east") => "west",
            (Mirror::FrontBack, "west") => "east",
            _ => d,
        }
        .to_owned()
    }

    /// The axis it flips (`z` for left-right, `x` for front-back).
    fn axis(self) -> Option<char> {
        match self {
            Mirror::None => None,
            Mirror::LeftRight => Some('z'),
            Mirror::FrontBack => Some('x'),
        }
    }

    /// `Mirror.mirror(int, int)` for 16 steps.
    pub fn mirror_16(self, r: i32) -> i32 {
        let (max, half) = (16, 8);
        let j = if r > half { r - max } else { r };
        match self {
            Mirror::LeftRight => (max - j).rem_euclid(max),
            Mirror::FrontBack => (half - j + max).rem_euclid(max),
            Mirror::None => r,
        }
    }
}

/// `StructurePlaceSettings` as a schematic uses them: rotation and mirror (pivot at origin).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct Settings {
    pub rotation: Rotation,
    pub mirror: Mirror,
}

/// `StructureTemplate.transform(pos, mirror, rotation, ZERO)`.
pub fn transform_pos(p: [i32; 3], s: Settings) -> [i32; 3] {
    let [mut x, y, mut z] = p;
    match s.mirror {
        Mirror::LeftRight => z = -z,
        Mirror::FrontBack => x = -x,
        Mirror::None => {}
    }
    match s.rotation {
        Rotation::Counterclockwise90 => [z, y, -x],
        Rotation::Clockwise90 => [-z, y, x],
        Rotation::Clockwise180 => [-x, y, -z],
        Rotation::None => [x, y, z],
    }
}

/// `StructureTemplate.transform(Vec3, mirror, rotation, ZERO)`.
pub fn transform_vec(v: [f64; 3], s: Settings) -> [f64; 3] {
    let [mut x, y, mut z] = v;
    match s.mirror {
        Mirror::LeftRight => z = 1.0 - z,
        Mirror::FrontBack => x = 1.0 - x,
        Mirror::None => {}
    }
    match s.rotation {
        Rotation::Counterclockwise90 => [z, y, 1.0 - x],
        Rotation::Clockwise90 => [1.0 - z, y, x],
        Rotation::Clockwise180 => [1.0 - x, y, 1.0 - z],
        Rotation::None => [x, y, z],
    }
}

/// An entity's yaw after `Entity.mirror` and `Entity.rotate` (`placeEntities`).
pub fn transform_yaw(yaw: f32, s: Settings) -> f32 {
    let wrap = |f: f32| {
        let mut f = f % 360.0;
        if f >= 180.0 {
            f -= 360.0;
        }
        if f < -180.0 {
            f += 360.0;
        }
        f
    };
    let w = wrap(yaw);
    let rotated = w + 90.0 * s.rotation.quarters() as f32;
    let mirrored = match s.mirror {
        Mirror::FrontBack => -w,
        Mirror::LeftRight => 180.0 - w,
        Mirror::None => w,
    };
    rotated + mirrored - yaw
}

/// A placement: anchor plus settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub anchor: [i32; 3],
    pub settings: Settings,
}

impl Placement {
    pub fn new(anchor: [i32; 3], settings: Settings) -> Placement {
        Placement { anchor, settings }
    }

    /// Where a template position lands.
    pub fn world(&self, local: [i32; 3]) -> [i32; 3] {
        let t = transform_pos(local, self.settings);
        [t[0] + self.anchor[0], t[1] + self.anchor[1], t[2] + self.anchor[2]]
    }

    pub fn world_vec(&self, local: [f64; 3]) -> [f64; 3] {
        let t = transform_vec(local, self.settings);
        [t[0] + self.anchor[0] as f64, t[1] + self.anchor[1] as f64, t[2] + self.anchor[2] as f64]
    }
}

fn axis_of(d: &str) -> char {
    match d {
        "east" | "west" => 'x',
        "north" | "south" => 'z',
        _ => 'y',
    }
}

/// `state.mirror(mirror).rotate(rotation)`, by property (see the module documentation).
pub fn transform_state(state: &State, s: Settings) -> State {
    let mut out = mirror_state(state, s.mirror);
    if s.rotation != Rotation::None {
        out = rotate_state(&out, s.rotation);
    }
    out
}

/// `BlockState.mirror`.
pub fn mirror_state(state: &State, m: Mirror) -> State {
    let Some(axis) = m.axis() else { return state.clone() };
    let mut out = state.clone();
    let facing = state.get("facing").map(str::to_owned);
    let is_stairs = state.name.ends_with("_stairs");
    for (k, v) in out.properties.iter_mut() {
        match k.as_str() {
            "facing" | "horizontal_facing" => {
                if is_stairs {
                    // `StairBlock.mirror`: only a facing along the mirrored axis turns round.
                    if axis_of(v) == axis {
                        *v = m.mirror_dir(v);
                    }
                } else {
                    *v = m.mirror_dir(v);
                }
            }
            "rotation" => {
                if let Ok(r) = v.parse::<i32>() {
                    *v = m.mirror_16(r).to_string();
                }
            }
            "hinge" => {
                *v = if v == "left" { "right".into() } else { "left".into() };
            }
            "orientation" => {
                if let Some((front, top)) = v.split_once('_') {
                    *v = format!("{}_{}", m.mirror_dir(front), m.mirror_dir(top));
                }
            }
            _ => {}
        }
    }
    // Chest halves swap (`ChestBlock.mirror`).
    if state.get("type").is_some_and(|t| t == "left" || t == "right") {
        let t = if state.get("type") == Some("left") { "right" } else { "left" };
        out.set("type", t);
    }
    // Stair corners swap sides when the stairs turned round.
    if is_stairs && facing.as_deref().is_some_and(|f| axis_of(f) == axis) {
        if let Some(shape) = state.get("shape") {
            let swapped = match shape {
                "inner_left" => "inner_right",
                "inner_right" => "inner_left",
                "outer_left" => "outer_right",
                "outer_right" => "outer_left",
                other => other,
            };
            out.set("shape", swapped);
        }
    }
    // Sides of fences, panes, walls, wires, vines: the mirrored pair swaps.
    let pair = if axis == 'z' { ("north", "south") } else { ("east", "west") };
    swap_sides(&mut out, pair);
    if let Some(shape) = state.get("shape")
        && is_rail(&state.name)
    {
        out.set("shape", mirror_rail(shape, m));
    }
    out
}

/// `BlockState.rotate`.
pub fn rotate_state(state: &State, r: Rotation) -> State {
    let mut out = state.clone();
    let odd = r.quarters() % 2 == 1;
    for (k, v) in out.properties.iter_mut() {
        match k.as_str() {
            "facing" | "horizontal_facing" => *v = r.rotate_dir(v),
            "axis" | "horizontal_axis" if odd => {
                *v = match v.as_str() {
                    "x" => "z".into(),
                    "z" => "x".into(),
                    other => other.into(),
                };
            }
            "rotation" => {
                if let Ok(n) = v.parse::<i32>() {
                    *v = r.rotate_16(n).to_string();
                }
            }
            "orientation" => {
                if let Some((front, top)) = v.split_once('_') {
                    *v = format!("{}_{}", r.rotate_dir(front), r.rotate_dir(top));
                }
            }
            // `DirectionalAxisKineticBlock.rotate`.
            "axis_along_first" if odd => {
                *v = if v == "true" { "false".into() } else { "true".into() };
            }
            _ => {}
        }
    }
    // The four sides move round with the turn.
    let sides = ["north", "east", "south", "west"];
    if sides.iter().all(|s| state.get(s).is_some()) {
        let old: Vec<String> = sides.iter().map(|s| state.get(s).unwrap_or("").to_owned()).collect();
        for (i, s) in sides.iter().enumerate() {
            let to = sides[(i + r.quarters() as usize) % 4];
            out.set(to, old[i].clone());
            let _ = s;
        }
    }
    if let Some(shape) = state.get("shape")
        && is_rail(&state.name)
    {
        out.set("shape", rotate_rail(shape, r));
    }
    out
}

fn swap_sides(s: &mut State, (a, b): (&str, &str)) {
    let (Some(va), Some(vb)) = (s.get(a).map(str::to_owned), s.get(b).map(str::to_owned)) else { return };
    s.set(a, vb);
    s.set(b, va);
}

fn is_rail(name: &str) -> bool {
    name.ends_with("rail")
}

/// A rail shape's two ends (or the ascending side), turned.
fn rotate_rail(shape: &str, r: Rotation) -> String {
    let map = |d: &str| r.rotate_dir(d);
    rail_by_ends(shape, map)
}

fn mirror_rail(shape: &str, m: Mirror) -> String {
    let map = |d: &str| m.mirror_dir(d);
    rail_by_ends(shape, map)
}

/// `RailShape` by its ends: `north_south`, `south_east`, `ascending_east`...
fn rail_by_ends(shape: &str, map: impl Fn(&str) -> String) -> String {
    if let Some(d) = shape.strip_prefix("ascending_") {
        return format!("ascending_{}", map(d));
    }
    let Some((a, b)) = shape.split_once('_') else { return shape.to_owned() };
    let (a, b) = (map(a), map(b));
    // Vanilla's names put north/south first and east/west second.
    let rank = |d: &str| match d {
        "north" | "south" => 0,
        _ => 1,
    };
    match (a.as_str(), b.as_str()) {
        ("north", "south") | ("south", "north") => "north_south".into(),
        ("east", "west") | ("west", "east") => "east_west".into(),
        _ if rank(&a) <= rank(&b) => format!("{a}_{b}"),
        _ => format!("{b}_{a}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(s: &str) -> State {
        State::parse(s)
    }

    #[test]
    fn positions_follow_vanilla_transform() {
        let s = |rotation, mirror| Settings { rotation, mirror };
        assert_eq!(transform_pos([1, 2, 3], s(Rotation::Clockwise90, Mirror::None)), [-3, 2, 1]);
        assert_eq!(transform_pos([1, 2, 3], s(Rotation::Counterclockwise90, Mirror::None)), [3, 2, -1]);
        assert_eq!(transform_pos([1, 2, 3], s(Rotation::Clockwise180, Mirror::None)), [-1, 2, -3]);
        assert_eq!(transform_pos([1, 2, 3], s(Rotation::None, Mirror::LeftRight)), [1, 2, -3]);
        assert_eq!(transform_pos([1, 2, 3], s(Rotation::Clockwise90, Mirror::FrontBack)), [-3, 2, -1]);
    }

    #[test]
    fn block_states_turn_like_vanilla() {
        let cw = |s: &str| rotate_state(&st(s), Rotation::Clockwise90).to_command();
        assert_eq!(cw("minecraft:oak_log[axis=x]"), "minecraft:oak_log[axis=z]");
        assert_eq!(cw("minecraft:oak_sign[rotation=15,waterlogged=false]"), "minecraft:oak_sign[rotation=3,waterlogged=false]");
        assert_eq!(
            cw("minecraft:oak_fence[east=false,north=true,south=false,waterlogged=false,west=false]"),
            "minecraft:oak_fence[east=true,north=false,south=false,waterlogged=false,west=false]"
        );
        assert_eq!(cw("minecraft:rail[shape=north_east,waterlogged=false]"), "minecraft:rail[shape=south_east,waterlogged=false]");
        assert_eq!(cw("minecraft:rail[shape=ascending_north,waterlogged=false]"), "minecraft:rail[shape=ascending_east,waterlogged=false]");
        assert_eq!(
            cw("create:gearbox_like[axis_along_first=true,facing=up]"),
            "create:gearbox_like[axis_along_first=false,facing=up]"
        );
    }

    #[test]
    fn mirrors_swap_hands_and_corners() {
        let lr = |s: &str| mirror_state(&st(s), Mirror::LeftRight).to_command();
        assert_eq!(
            lr("minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]"),
            "minecraft:oak_door[facing=south,half=lower,hinge=right,open=false,powered=false]"
        );
        assert_eq!(
            lr("minecraft:chest[facing=east,type=left,waterlogged=false]"),
            "minecraft:chest[facing=east,type=right,waterlogged=false]"
        );
        // Stairs facing across the mirror keep their shape (`StairBlock.mirror`).
        assert_eq!(
            lr("minecraft:oak_stairs[facing=east,half=bottom,shape=inner_left,waterlogged=false]"),
            "minecraft:oak_stairs[facing=east,half=bottom,shape=inner_left,waterlogged=false]"
        );
        assert_eq!(
            lr("minecraft:oak_stairs[facing=north,half=bottom,shape=inner_left,waterlogged=false]"),
            "minecraft:oak_stairs[facing=south,half=bottom,shape=inner_right,waterlogged=false]"
        );
        assert_eq!(Mirror::LeftRight.mirror_16(4), 12);
        assert_eq!(Mirror::FrontBack.mirror_16(4), 4);
        assert_eq!(Mirror::FrontBack.mirror_16(0), 8);
    }
}
