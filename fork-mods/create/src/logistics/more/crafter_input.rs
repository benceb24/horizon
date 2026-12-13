//! Mechanical crafters' connected inputs (`ConnectedInputHandler`, `EdgeInteractionHandler`): a
//! wrench on the edge between two crafters facing the same way joins (or splits) their inputs, so
//! one funnel or hopper fills the whole group, in `invOrdering` (top row first, then along the
//! row).
//!
//! Saved as Create saves it: `ConnectedInput { Controller, Data: [{X, Y, Z}] }`, the controller
//! holding every member's offset, the others the offset to their controller.
//!
//! Port: Create splits a group when a member is removed (`onRemove`); the port has no removal
//! hook for crafters, so each crafter's tick repairs its group: a member whose controller is gone
//! stands alone, a controller drops members that are gone or left it.

use mod_api::{Compound, Host, LevelRef, ServerHost, Tag};

use crate::kinetics::geometry::{Axis, Dir};
use crate::kinetics::world::get_i32;

pub const CONNECTED: &str = "ConnectedInput";
pub const ID: &str = "create:mechanical_crafter";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub controller: bool,
    pub data: Vec<[i32; 3]>,
}

impl Input {
    fn alone() -> Input {
        Input { controller: true, data: vec![[0, 0, 0]] }
    }

    pub fn read(nbt: &Compound) -> Input {
        let Some(Tag::Compound(c)) = nbt.get(&CONNECTED.into()) else { return Input::alone() };
        let data: Vec<[i32; 3]> = match c.get(&"Data".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(p) => Some([get_i32(p, "X"), get_i32(p, "Y"), get_i32(p, "Z")]),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        if data.is_empty() {
            return Input::alone();
        }
        Input { controller: get_i32(c, "Controller") != 0, data }
    }

    pub fn write(&self, nbt: &mut Compound) {
        let mut c = Compound::new();
        c.insert("Controller".into(), Tag::Byte(self.controller as i8));
        let list = self
            .data
            .iter()
            .map(|p| {
                let mut d = Compound::new();
                d.insert("X".into(), Tag::Int(p[0]));
                d.insert("Y".into(), Tag::Int(p[1]));
                d.insert("Z".into(), Tag::Int(p[2]));
                Tag::Compound(d)
            })
            .collect();
        c.insert("Data".into(), Tag::List(list));
        nbt.insert(CONNECTED.into(), Tag::Compound(c));
    }

    /// `attachTo`.
    fn attached(controller: [i32; 3], me: [i32; 3]) -> Input {
        Input { controller: false, data: vec![sub(controller, me)] }
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn is_crafter(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| b.id(host) == ID)
}

fn facing(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Dir> {
    level.block_property(host, pos, "facing").and_then(|f| Dir::parse(&f))
}

fn input_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Input> {
    if !is_crafter(host, level, pos) {
        return None;
    }
    host.block_entity(level, pos)?.data(host).map(|d| Input::read(&d))
}

fn store(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], input: &Input) {
    let Some(e) = host.block_entity(level, pos) else { return };
    let mut c = Compound::new();
    input.write(&mut c);
    let _ = e.merge_data(host, c);
}

/// `ConnectedInputHandler.shouldConnect`.
pub fn should_connect(host: &dyn Host, level: LevelRef, pos: [i32; 3], face: Dir, direction: Dir) -> bool {
    let Some(own) = facing(host, level, pos) else { return false };
    if direction.axis() == own.axis() || face == own {
        return false;
    }
    let next = add(pos, direction.normal());
    is_crafter(host, level, next) && facing(host, level, next) == Some(own)
}

/// `EdgeInteractionHandler.getActivatedDirection`: the edge strip of `face` the hit is in.
pub fn activated_direction(host: &dyn Host, level: LevelRef, pos: [i32; 3], face: Dir, hit: [f64; 3]) -> Option<Dir> {
    let solid = |p: [i32; 3]| {
        let f = crate::fluids::parse_dir(face.opposite().name()).unwrap_or(mod_api::Direction::North);
        crate::fluids::pipes::solid_face(host, level, p, f)
    };
    if solid(add(pos, face.normal())) {
        return None;
    }
    for d in Dir::ALL {
        if d.axis() == face.axis() {
            continue;
        }
        let neighbour = add(pos, d.normal());
        if solid(add(neighbour, face.normal())) || !should_connect(host, level, pos, face, d) {
            continue;
        }
        // `getBB`: the block shrunk to its 3/16 strip along `d`, reaching 3/16 into the next.
        let n = d.normal();
        let mut lo = [0.0f64; 3];
        let mut hi = [1.0f64; 3];
        for i in 0..3 {
            if n[i] != 0 {
                let m = 0.625;
                hi[i] -= m;
                lo[i] += m / 2.0 + f64::from(n[i]) / 2.0;
                hi[i] += m / 2.0 + f64::from(n[i]) / 2.0;
            }
            lo[i] += f64::from(pos[i]) - 1.0 / 256.0;
            hi[i] += f64::from(pos[i]) + 1.0 / 256.0;
        }
        if (0..3).all(|i| hit[i] >= lo[i] && hit[i] <= hi[i]) {
            return Some(d);
        }
    }
    None
}

/// Where `toggle` reads and writes the crafters' `ConnectedInput`: the world, or a ponder scene.
pub trait Inputs {
    /// The crafter's input at `pos` (`None`: no crafter there).
    fn input(&self, pos: [i32; 3]) -> Option<Input>;
    fn store(&mut self, pos: [i32; 3], input: &Input);
}

struct World<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
}

impl Inputs for World<'_> {
    fn input(&self, pos: [i32; 3]) -> Option<Input> {
        input_at(&*self.host, self.level, pos)
    }
    fn store(&mut self, pos: [i32; 3], input: &Input) {
        store(self.host, self.level, pos, input);
    }
}

/// `toggleConnection`: join the groups of `pos` and `pos2`, or split them where they meet.
pub fn toggle(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], pos2: [i32; 3]) {
    toggle_in(&mut World { host, level }, pos, pos2);
}

/// [`toggle`] on any [`Inputs`].
pub fn toggle_in(w: &mut dyn Inputs, pos: [i32; 3], pos2: [i32; 3]) {
    let (Some(i1), Some(i2)) = (w.input(pos), w.input(pos2)) else { return };
    let c1 = add(pos, i1.data[0]);
    let c2 = add(pos2, i2.data[0]);
    if c1 != c2 {
        let k1 = if i1.controller { pos } else { c1 };
        let k2 = if i2.controller { pos2 } else { c2 };
        let (Some(mut in1), Some(in2)) = (w.input(k1), w.input(k2)) else { return };
        // `connectControllers`.
        for off in in2.data.iter().filter(|o| **o != [0, 0, 0]) {
            let member = add(k2, *off);
            if w.input(member).is_some() {
                w.store(member, &Input::attached(k1, member));
                in1.data.push(sub(member, k1));
            }
        }
        w.store(k2, &Input::attached(k1, k2));
        in1.data.push(sub(k2, k1));
        w.store(k1, &in1);
        return;
    }
    let Some(controller) = w.input(c1) else { return };
    let mut positions: Vec<[i32; 3]> = controller.data.iter().map(|o| add(c1, *o)).collect();
    positions.retain(|p| *p != pos && *p != pos2);
    let mut frontier = vec![pos2];
    let mut split = Vec::new();
    while let Some(current) = frontier.pop() {
        for d in Dir::ALL {
            let next = add(current, d.normal());
            if let Some(i) = positions.iter().position(|p| *p == next) {
                positions.remove(i);
                split.push(next);
                frontier.push(next);
            }
        }
    }
    init_and_add_all(w, pos, &positions);
    init_and_add_all(w, pos2, &split);
}

/// `initAndAddAll`: `at` becomes the controller of `positions`.
fn init_and_add_all(w: &mut dyn Inputs, at: [i32; 3], positions: &[[i32; 3]]) {
    let mut own = Input::alone();
    for p in positions {
        if w.input(*p).is_some() {
            w.store(*p, &Input::attached(at, *p));
            own.data.push(sub(*p, at));
        }
    }
    w.store(at, &own);
}

/// The group's members in `invOrdering`, as the item handler of any crafter of it fills them.
pub fn members(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let Some(input) = input_at(host, level, pos) else { return vec![pos] };
    let (controller, input) = if input.controller {
        (pos, input)
    } else {
        let c = add(pos, input.data[0]);
        match input_at(host, level, c) {
            Some(ci) if ci.controller && c != pos => (c, ci),
            // `getInventories` of a member whose controller is gone: nothing.
            _ => return Vec::new(),
        }
    };
    let f = facing(host, level, controller).unwrap_or(Dir::South);
    let compare = match f {
        Dir::North | Dir::South => Axis::X,
        _ => Axis::Z,
    };
    let step = if f.positive() { 1 } else { -1 };
    let modifier = step * if compare == Axis::Z { -1 } else { 1 };
    let mut data = input.data.clone();
    data.sort_by(|a, b| {
        let c = |p: &[i32; 3]| if compare == Axis::X { p[0] } else { p[2] };
        b[1].cmp(&a[1]).then((modifier * c(a).cmp(&c(b)) as i32).cmp(&0))
    });
    data.into_iter().map(|o| add(controller, o)).filter(|p| is_crafter(host, level, *p)).collect()
}

/// The repair a crafter's tick does on its own `ConnectedInput` (see the module notes); true
/// when it changed.
pub fn repair(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &mut Compound) -> bool {
    if !nbt.contains_key(&CONNECTED.into()) {
        return false;
    }
    let input = Input::read(nbt);
    if !input.controller {
        let c = add(pos, input.data[0]);
        let ok = input_at(&*host, level, c)
            .is_some_and(|ci| ci.controller && ci.data.iter().any(|o| add(c, *o) == pos));
        if !ok {
            Input::alone().write(nbt);
            return true;
        }
        return false;
    }
    let mut kept = input.clone();
    kept.data.retain(|o| {
        *o == [0, 0, 0] || {
            let m = add(pos, *o);
            input_at(&*host, level, m).is_some_and(|mi| !mi.controller && add(m, mi.data[0]) == pos)
        }
    });
    if kept != input {
        kept.write(nbt);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_as_create_does() {
        let i = Input { controller: false, data: vec![[1, 0, -1]] };
        let mut nbt = Compound::new();
        i.write(&mut nbt);
        assert_eq!(Input::read(&nbt), i);
        assert_eq!(Input::read(&Compound::new()), Input::alone());
    }
}
