//! The scene DSL: `SceneBuilder` with its `world()`, `overlay()`, `effects()` and `special()`
//! parts, and `CreateSceneBuilder`'s additions, one method for each Java method, in snake
//! case. A Java scene transliterates line by line:
//!
//! ```text
//! scene.world().showSection(util.select().layer(0), Direction.UP);
//! scene.overlay().showText(60).pointAt(v).placeNearTarget().attachKeyFrame().text("...");
//! ```
//! becomes
//! ```text
//! scene.world().show_section(util.layer(0), Dir::Up);
//! scene.overlay().show_text(60).point_at(v).place_near_target().attach_key_frame().text("...");
//! ```
//! Java's `ItemStack`s and block states become `scene.item("minecraft:copper_ingot")` and
//! `State::parse("create:andesite_casing")`; lambdas on block entities become the named
//! Create methods below (`press_start`, `mixer_start`, ...).

use std::cell::RefCell;
use std::rc::Rc;

use mod_api::{ClientHost, Compound, HostBlockStates, ItemStack};

use super::scene::{
    self, BASE, InputSpec, Instruction, Link, OverlayKind, Palette, Play, Pointing, Script, Shape, Slot, Step,
    TextSpec,
};
use super::selection::{Dir, Pos, Selection, Util, V3, normal_of, vadd, vscale};
use super::sim::{self, BeltItem, Entity, EntityKind, ParrotPose, Particle, ParticleKind};
use crate::schematics::core::template::State;
use crate::ui::{Icon, icons};

/// An item a scene shows (`new ItemStack(item, count)`), looked up when the scene plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub count: u32,
}

impl Item {
    /// The stack, if this game has the item.
    pub fn stack(&self, host: &dyn ClientHost) -> Option<ItemStack> {
        crate::processing::items::stack_of(host, &self.id, self.count)
    }
}

/// `new ItemStack(item)`; a bare id is Create's.
pub fn item(id: &str) -> Item {
    Item { id: super::registry::full_id(id), count: 1 }
}

/// `new ItemStack(item, count)`.
pub fn items(id: &str, count: u32) -> Item {
    Item { id: super::registry::full_id(id), count }
}

/// What Java passes as an outline's slot (`new Object()`): a fresh one each call.
pub fn new_slot() -> Slot {
    thread_local! {
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0x1000) };
    }
    NEXT.with(|n| {
        let v = n.get();
        n.set(v + 1);
        v
    })
}

/// What Java uses as an outline's slot: any object; here an id, a position, a vector or a name.
pub trait IntoSlot {
    fn into_slot(self) -> Slot;
}

impl IntoSlot for Slot {
    fn into_slot(self) -> Slot {
        self
    }
}

impl IntoSlot for Pos {
    fn into_slot(self) -> Slot {
        hash_slot(&self)
    }
}

impl IntoSlot for V3 {
    fn into_slot(self) -> Slot {
        hash_slot(&self.map(f64::to_bits))
    }
}

impl IntoSlot for &str {
    fn into_slot(self) -> Slot {
        hash_slot(&self)
    }
}

impl IntoSlot for Selection {
    fn into_slot(self) -> Slot {
        hash_slot(&self.iter().collect::<Vec<_>>())
    }
}

fn hash_slot(v: &impl std::hash::Hash) -> Slot {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish() | (1 << 63)
}

/// `AABB`: a box in scene coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: V3,
    pub max: V3,
}

impl Aabb {
    /// `new AABB(a, b)`: the box between two corners.
    pub fn new(a: V3, b: V3) -> Aabb {
        Aabb {
            min: [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])],
            max: [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])],
        }
    }
    /// `new AABB(pos)`: the block's cube.
    pub fn of(p: Pos) -> Aabb {
        let a = [p[0] as f64, p[1] as f64, p[2] as f64];
        Aabb::new(a, [a[0] + 1.0, a[1] + 1.0, a[2] + 1.0])
    }
    pub fn inflate(self, x: f64, y: f64, z: f64) -> Aabb {
        Aabb { min: [self.min[0] - x, self.min[1] - y, self.min[2] - z], max: [self.max[0] + x, self.max[1] + y, self.max[2] + z] }
    }
    pub fn inflate_all(self, v: f64) -> Aabb {
        self.inflate(v, v, v)
    }
    pub fn deflate(self, v: f64) -> Aabb {
        self.inflate(-v, -v, -v)
    }
    /// `move`.
    /// `move(BlockPos)`.
    pub fn move_pos(self, p: Pos) -> Aabb {
        self.move_by(p[0] as f64, p[1] as f64, p[2] as f64)
    }
    pub fn move_by(self, x: f64, y: f64, z: f64) -> Aabb {
        Aabb { min: vadd(self.min, [x, y, z]), max: vadd(self.max, [x, y, z]) }
    }
    /// `contract`: a negative amount moves the low side up, a positive the high side down.
    pub fn contract(self, x: f64, y: f64, z: f64) -> Aabb {
        let (mut min, mut max) = (self.min, self.max);
        for (i, v) in [x, y, z].into_iter().enumerate() {
            if v < 0.0 {
                min[i] -= v;
            } else if v > 0.0 {
                max[i] -= v;
            }
        }
        Aabb { min, max }
    }
    /// `expandTowards`.
    pub fn expand_towards(self, x: f64, y: f64, z: f64) -> Aabb {
        let (mut min, mut max) = (self.min, self.max);
        for (i, v) in [x, y, z].into_iter().enumerate() {
            if v < 0.0 {
                min[i] += v;
            } else {
                max[i] += v;
            }
        }
        Aabb { min, max }
    }
    pub fn center(self) -> V3 {
        vscale(vadd(self.min, self.max), 0.5)
    }
}

/// `block.defaultBlockState().setValue(...)` in a chain: `State::new(id).with("axis", "x")`.
pub trait StateExt {
    fn with(self, key: &str, value: impl ToString) -> State;
}

impl StateExt for State {
    fn with(mut self, key: &str, value: impl ToString) -> State {
        let value = value.to_string();
        match self.properties.iter_mut().find(|(k, _)| k == key) {
            Some(p) => p.1 = value,
            None => {
                self.properties.push((key.to_owned(), value));
                self.properties.sort();
            }
        }
        self
    }
}

/// `nbt.putInt` and friends, for `modify_block_entity_nbt`.
pub fn put_int(nbt: &mut Compound, key: &str, v: i32) {
    nbt.insert(key.into(), mod_api::Tag::Int(v));
}
pub fn put_float(nbt: &mut Compound, key: &str, v: f32) {
    nbt.insert(key.into(), mod_api::Tag::Float(v.to_bits()));
}
pub fn put_bool(nbt: &mut Compound, key: &str, v: bool) {
    nbt.insert(key.into(), mod_api::Tag::Byte(v as i8));
}
pub fn put_string(nbt: &mut Compound, key: &str, v: &str) {
    nbt.insert(key.into(), mod_api::Tag::String(v.into()));
}

/// `PressingBehaviour.Mode`.
pub use crate::processing::press::Mode as PressMode;

pub struct SceneBuilder<'h> {
    pub host: &'h dyn ClientHost,
    pub util: Util,
    script: Script,
    next_link: Link,
    next_overlay: u32,
    texts: u32,
}

impl<'h> SceneBuilder<'h> {
    pub fn new(host: &'h dyn ClientHost, util: Util, schematic: &str) -> SceneBuilder<'h> {
        SceneBuilder {
            host,
            util,
            script: Script {
                id: String::new(),
                title: String::new(),
                schematic: schematic.to_string(),
                base_x: 0,
                base_z: 0,
                base_size: util.size[0].max(util.size[2]),
                scale: 1.0,
                y_offset: 0.0,
                shadow: true,
                instructions: Vec::new(),
            },
            next_link: BASE + 1,
            next_overlay: 1,
            texts: 0,
        }
    }

    pub fn finish(self) -> Script {
        self.script
    }

    pub fn add_instruction(&mut self, i: Instruction) {
        self.script.instructions.push(i);
    }

    /// `PonderInstruction.simple`.
    pub fn add_once(&mut self, f: impl Fn(&mut Play, &dyn ClientHost) + 'static) {
        self.add_instruction(Instruction::once(Rc::new(f)));
    }

    fn link(&mut self) -> Link {
        let l = self.next_link;
        self.next_link += 1;
        l
    }

    fn overlay_id(&mut self) -> u32 {
        let i = self.next_overlay;
        self.next_overlay += 1;
        i
    }

    // `SceneBuilder`

    pub fn title(&mut self, id: &str, title: &str) {
        self.script.id = id.to_string();
        self.script.title = title.to_string();
    }
    pub fn configure_base_plate(&mut self, x: i32, z: i32, size: i32) {
        self.script.base_x = x;
        self.script.base_z = z;
        self.script.base_size = size;
    }
    pub fn scale_scene_view(&mut self, factor: f32) {
        self.script.scale = factor;
    }
    pub fn remove_shadow(&mut self) {
        self.script.shadow = false;
    }
    pub fn set_scene_offset_y(&mut self, y: f32) {
        self.script.y_offset = y;
    }
    pub fn show_base_plate(&mut self) {
        let (x, z, s) = (self.script.base_x, self.script.base_z, self.script.base_size);
        let sel = self.util.cuboid([x, 0, z], [s - 1, 0, s - 1]);
        self.world().show_section(sel, Dir::Up);
    }
    pub fn idle(&mut self, ticks: i32) {
        self.add_instruction(Instruction::delay(ticks));
    }
    pub fn idle_seconds(&mut self, seconds: i32) {
        self.idle(seconds * 20);
    }
    pub fn mark_as_finished(&mut self) {
        self.add_instruction(Instruction::mark_finished());
    }
    pub fn set_next_up_enabled(&mut self, enabled: bool) {
        self.add_once(move |p, _| p.next_up = enabled);
    }
    /// `RotateSceneInstruction` (relative): the camera turns about the vertical.
    pub fn rotate_camera_y(&mut self, degrees: f32) {
        self.add_once(move |p, _| p.rot_y_target += degrees);
    }
    pub fn add_keyframe(&mut self) {
        self.add_instruction(Instruction::keyframe(false));
    }
    pub fn add_lazy_keyframe(&mut self) {
        self.add_instruction(Instruction::keyframe(true));
    }

    pub fn world(&mut self) -> World<'_, 'h> {
        World(self)
    }
    pub fn overlay(&mut self) -> Overlay<'_, 'h> {
        Overlay(self)
    }
    pub fn effects(&mut self) -> Effects<'_, 'h> {
        Effects(self)
    }
    pub fn special(&mut self) -> Special<'_, 'h> {
        Special(self)
    }
}

/// `WorldInstructions` and `CreateSceneBuilder.WorldInstructions`.
pub struct World<'a, 'h>(&'a mut SceneBuilder<'h>);

impl World<'_, '_> {
    pub fn show_section(self, sel: Selection, from: Dir) {
        let link = self.0.link();
        self.0.add_instruction(scene::display_section(15, Some(from), sel, Some(BASE), link));
    }
    pub fn show_section_and_merge(self, sel: Selection, from: Dir, onto: Link) {
        let link = self.0.link();
        self.0.add_instruction(scene::display_section(15, Some(from), sel, Some(onto), link));
    }
    pub fn glue_block_onto(self, pos: Pos, from: Dir, onto: Link) {
        self.show_section_and_merge(Selection::of(pos), from, onto);
    }
    pub fn show_independent_section(self, sel: Selection, from: Dir) -> Link {
        let link = self.0.link();
        self.0.add_instruction(scene::display_section(15, Some(from), sel, None, link));
        link
    }
    pub fn show_independent_section_immediately(self, sel: Selection) -> Link {
        let link = self.0.link();
        self.0.add_instruction(scene::display_section(0, Some(Dir::Down), sel, None, link));
        link
    }
    pub fn hide_section(self, sel: Selection, to: Dir) {
        let link = self.0.link();
        self.0.add_once(move |p, _| {
            if let Some(base) = p.section_mut(BASE) {
                base.selection.remove_all(&sel);
            }
            let mut s = scene::Section::new(sel.clone());
            s.visible = true;
            s.fade = 1.0;
            s.prev_fade = 1.0;
            p.sections.insert(link, s);
        });
        self.0.add_instruction(scene::fade_out_section(15, Some(to), link));
    }
    pub fn hide_independent_section(self, link: Link, to: Dir) {
        self.0.add_instruction(scene::fade_out_section(15, Some(to), link));
    }
    pub fn restore_blocks(self, sel: Selection) {
        self.0.add_once(move |p, _| p.level.restore_blocks(&sel));
    }
    pub fn make_section_independent(self, sel: Selection) -> Link {
        let link = self.0.link();
        self.0.add_once(move |p, _| {
            if let Some(base) = p.section_mut(BASE) {
                base.selection.remove_all(&sel);
            }
            let mut s = scene::Section::new(sel.clone());
            s.visible = true;
            s.fade = 1.0;
            s.prev_fade = 1.0;
            p.sections.insert(link, s);
        });
        link
    }
    pub fn rotate_section(self, link: Link, x: f64, y: f64, z: f64, ticks: i32) {
        self.0.add_instruction(scene::animate_section(link, [x, y, z], ticks, true));
    }
    pub fn configure_center_of_rotation(self, link: Link, anchor: V3) {
        self.0.add_once(move |p, _| {
            if let Some(s) = p.section_mut(link) {
                s.center = Some(anchor);
            }
        });
    }
    pub fn configure_stabilization(self, link: Link, anchor: V3) {
        self.0.add_once(move |p, _| {
            if let Some(s) = p.section_mut(link) {
                s.stabilization = Some(anchor);
            }
        });
    }
    pub fn move_section(self, link: Link, offset: V3, ticks: i32) {
        self.0.add_instruction(scene::animate_section(link, offset, ticks, false));
    }

    /// `ReplaceBlocksInstruction`.
    fn replace(self, sel: Selection, f: impl Fn(&State) -> State + 'static, replace_air: bool, particles: bool) {
        self.0.add_once(move |p, _| {
            for pos in sel.iter() {
                let air = p.level.is_air(pos);
                if air && !replace_air {
                    continue;
                }
                let old = p.level.state(pos).cloned().unwrap_or_else(|| State::new("minecraft:air"));
                if particles && !air {
                    destroy_particles(p, pos);
                }
                p.level.set(pos, f(&old));
            }
        });
    }
    pub fn set_blocks(self, sel: Selection, state: State, particles: bool) {
        self.replace(sel, move |_| state.clone(), true, particles);
    }
    pub fn set_block(self, pos: Pos, state: State, particles: bool) {
        self.set_blocks(Selection::of(pos), state, particles);
    }
    pub fn destroy_block(self, pos: Pos) {
        self.set_block(pos, State::new("minecraft:air"), true);
    }
    pub fn replace_blocks(self, sel: Selection, state: State, particles: bool) {
        self.replace(sel, move |_| state.clone(), false, particles);
    }
    pub fn modify_block(self, pos: Pos, f: impl Fn(&mut State) + 'static, particles: bool) {
        self.modify_blocks(Selection::of(pos), f, particles);
    }
    pub fn modify_blocks(self, sel: Selection, f: impl Fn(&mut State) + 'static, particles: bool) {
        self.replace(
            sel,
            move |s| {
                let mut s = s.clone();
                f(&mut s);
                s
            },
            false,
            particles,
        );
    }
    /// `cycleBlockProperty`: the property's next value, by the block's own order.
    pub fn cycle_block_property(self, pos: Pos, property: &'static str) {
        self.0.add_once(move |p, host| {
            let Some(state) = p.level.state(pos).cloned() else { return };
            let Some(next) = cycle(host, &state, property) else { return };
            if let Some(s) = p.level.state_mut(pos) {
                s.set(property, next);
            }
        });
    }
    /// `toggleRedstonePower`: `power` 0/15, `powered` and `lit` flipped where present.
    pub fn toggle_redstone_power(self, sel: Selection) {
        self.0.add_once(move |p, _| {
            for pos in sel.iter() {
                let Some(s) = p.level.state_mut(pos) else { continue };
                if let Some(v) = s.get("power").map(str::to_string) {
                    s.set("power", if v == "0" { "15" } else { "0" });
                }
                for key in ["powered", "lit"] {
                    if let Some(v) = s.get(key).map(str::to_string) {
                        s.set(key, if v == "true" { "false" } else { "true" });
                    }
                }
            }
        });
    }
    /// `modifyBlockEntityNBT` (any block entity in `sel`).
    pub fn modify_block_entity_nbt(self, sel: Selection, f: impl Fn(&mut Compound) + 'static) {
        self.0.add_once(move |p, _| {
            for pos in sel.iter() {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    f(nbt);
                }
            }
        });
    }
    /// `createEntity`: a mob standing at `pos`.
    pub fn create_entity(self, id: &str, pos: V3, yaw: f32) -> Link {
        self.create_entity_with(id, pos, yaw, Compound::new())
    }
    /// `createEntity` with fields set on the new entity (`entity.setColor(DyeColor.PINK)`), as
    /// `/summon` reads them.
    pub fn create_entity_with(self, id: &str, pos: V3, yaw: f32, data: Compound) -> Link {
        let link = self.0.link();
        let id = id.to_string();
        self.0.add_once(move |p, _| {
            p.entities.insert(
                link,
                Entity { pos, prev: pos, vel: [0.0; 3], kind: EntityKind::Mob { id: id.clone(), yaw, data: data.clone() } },
            );
        });
        link
    }
    /// `modifyEntity(link, e -> ((Sheep) e).setSheared(true))`: a mob's saved fields changed.
    pub fn modify_entity_data(self, link: Link, edit: impl Fn(&mut Compound) + 'static) {
        self.0.add_once(move |p, _| {
            if let Some(Entity { kind: EntityKind::Mob { data, .. }, .. }) = p.entities.get_mut(&link) {
                edit(data);
            }
        });
    }
    /// `createItemEntity`.
    pub fn create_item_entity(self, pos: V3, motion: V3, stack: Item) -> Link {
        let link = self.0.link();
        self.0.add_once(move |p, host| {
            if let Some(stack) = stack.stack(host) {
                p.entities.insert(link, Entity { pos, prev: pos, vel: motion, kind: EntityKind::Item { stack, age: 0 } });
            }
        });
        link
    }
    /// `modifyEntity(link, Entity::discard)`.
    pub fn discard_entity(self, link: Link) {
        self.0.add_once(move |p, _| {
            p.entities.remove(&link);
        });
    }
    /// `modifyEntities(ItemEntity.class, Entity::discard)`.
    pub fn discard_items(self) {
        self.0.add_once(|p, _| p.entities.retain(|_, e| !matches!(e.kind, EntityKind::Item { .. })));
    }
    /// `modifyEntities(<mob>.class, Entity::discard)`.
    pub fn discard_mobs(self, id: &'static str) {
        self.0.add_once(move |p, _| p.entities.retain(|_, e| !matches!(&e.kind, EntityKind::Mob { id: i, .. } if i == id)));
    }
    /// `incrementBlockBreakingProgress`.
    pub fn increment_block_breaking_progress(self, pos: Pos) {
        self.0.add_once(move |p, _| {
            let progress = p.level.breaking.get(&pos).copied().unwrap_or(-1) + 1;
            if progress == 9 {
                destroy_particles(p, pos);
                p.level.set(pos, State::new("minecraft:air"));
                p.level.breaking.remove(&pos);
            } else {
                p.level.breaking.insert(pos, progress + 1);
            }
        });
    }

    // `CreateSceneBuilder.WorldInstructions`

    pub fn set_kinetic_speed(self, sel: Selection, speed: f32) {
        self.modify_kinetic_speed(sel, move |_| speed);
    }
    pub fn multiply_kinetic_speed(self, sel: Selection, factor: f32) {
        self.modify_kinetic_speed(sel, move |s| s * factor);
    }
    pub fn modify_kinetic_speed(self, sel: Selection, f: impl Fn(f32) -> f32 + 'static) {
        self.0.add_once(move |p, host| sim::set_speed(&mut p.level, host, sel.iter(), &f));
    }
    /// `createItemOnBelt`: a stack put on the belt part at `pos`; its link stalls or changes it.
    pub fn create_item_on_belt(self, pos: Pos, side: Dir, stack: Item) -> Link {
        let link = self.0.link();
        self.0.add_once(move |p, host| {
            let Some(stack) = stack.stack(host) else { return };
            let Some((line, index)) = sim::belt_line(&p.level, pos) else { return };
            let mut t = crate::logistics::belt::Transported::new(stack, index as f32 + 0.5, (p.rng.next_f32() * 360.0) as i32);
            t.inserted_from = side;
            p.belt_items.push(BeltItem { link, start: line.start, t });
            sim::write_belt(p, host, line.start);
        });
        link
    }
    /// `createItemOnBeltLike`: onto a depot (held) or into a basin.
    pub fn create_item_on_belt_like(self, pos: Pos, _side: Dir, stack: Item) {
        self.0.add_once(move |p, host| {
            let Some(stack) = stack.stack(host) else { return };
            match p.level.name(pos) {
                "create:depot" | "create:weighted_ejector" => sim::set_depot_held(p, host, pos, Some(stack)),
                "create:belt" => {
                    if let Some((line, index)) = sim::belt_line(&p.level, pos) {
                        let t = crate::logistics::belt::Transported::new(stack, index as f32 + 0.5, 0);
                        p.belt_items.push(BeltItem { link: 0, start: line.start, t });
                        sim::write_belt(p, host, line.start);
                    }
                }
                _ => sim::add_display(p, host, pos, stack),
            }
        });
    }
    /// `removeItemsFromBelt`: what lies centred on that part (or on that depot).
    pub fn remove_items_from_belt(self, pos: Pos) {
        self.0.add_once(move |p, host| {
            if p.level.name(pos) == "create:belt" {
                let Some((line, index)) = sim::belt_line(&p.level, pos) else { return };
                let centre = index as f32 + 0.5;
                p.belt_items.retain(|b| b.start != line.start || (b.t.pos - centre).abs() > 0.52);
                sim::write_belt(p, host, line.start);
            } else {
                sim::clear_display(p, pos);
            }
        });
    }
    pub fn stall_belt_item(self, link: Link, stalled: bool) {
        self.0.add_once(move |p, _| {
            for b in p.belt_items.iter_mut().filter(|b| b.link == link) {
                b.t.locked = stalled;
            }
        });
    }
    pub fn change_belt_item_to(self, link: Link, stack: Item) {
        self.0.add_once(move |p, host| {
            let Some(stack) = stack.stack(host) else { return };
            let mut starts = Vec::new();
            for b in p.belt_items.iter_mut().filter(|b| b.link == link) {
                b.t.stack = stack.clone();
                starts.push(b.start);
            }
            for s in starts {
                sim::write_belt(p, host, s);
            }
        });
    }
    /// `pte.getPressingBehaviour().start(mode)`: the head goes down and back up.
    pub fn press_start(self, pos: Pos, mode: PressMode) {
        use crate::processing::press;
        self.0.add_once(move |p, _| {
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            let speed = crate::kinetics::world::get_f32(nbt, crate::kinetics::world::SPEED);
            nbt.insert(press::RUNNING.into(), crate::kinetics::world::bool_tag(true));
            nbt.insert(press::MODE.into(), mod_api::Tag::Int(mode as i32));
            nbt.insert(press::RATE.into(), mod_api::Tag::Int(press::rate(speed)));
            p.clocks.insert((pos, press::START), p.time);
        });
    }
    /// `makePressingParticleEffect`: crumbs of the stack fly out sideways.
    pub fn press_particles(self, at: V3, stack: Item) {
        self.0.add_once(move |p, host| {
            if p.skipping {
                return;
            }
            let Some(stack) = stack.stack(host) else { return };
            for _ in 0..20 {
                let m = [(p.rng.next_f64() - 0.5) * 0.25, 0.1 * p.rng.next_f64() * 0.5, (p.rng.next_f64() - 0.5) * 0.25];
                p.particles.push(item_particle(at, m, stack.clone(), &mut p.rng));
            }
        });
    }
    /// `makeCompactingParticleEffect`: crumbs rise out of the basin.
    pub fn compacting_particles(self, at: V3, stack: Item) {
        self.0.add_once(move |p, host| {
            if p.skipping {
                return;
            }
            let Some(stack) = stack.stack(host) else { return };
            for _ in 0..20 {
                let m = [(p.rng.next_f64() - 0.5) * 0.375, 0.1 + p.rng.next_f64() * 0.25, (p.rng.next_f64() - 0.5) * 0.375];
                p.particles.push(item_particle(vadd(at, [0.0, 0.25, 0.0]), m, stack.clone(), &mut p.rng));
            }
        });
    }
    /// `startProcessingBasin`: the mixer goes down, mixes `bottom_ticks`, comes back up.
    pub fn mixer_start(self, pos: Pos, bottom_ticks: i32) {
        use crate::processing::mixer;
        self.0.add_once(move |p, _| {
            let now = p.current;
            if let Some(nbt) = p.level.nbt_mut(pos) {
                nbt.insert(mixer::RUNNING.into(), crate::kinetics::world::bool_tag(true));
            }
            p.clocks.insert((pos, mixer::START), p.time);
            p.clocks.remove(&(pos, mixer::RESUME));
            p.mixers.retain(|m| m.pos != pos);
            p.mixers.push(sim::MixerRun { pos, started: now, bottom_ticks });
        });
    }
    /// `rotateBearing`: the bearing's top turns by `angle` over `ticks`.
    pub fn rotate_bearing(self, pos: Pos, angle: f32, ticks: i32) {
        use crate::contraptions::bearing::ANGLE;
        let start = Rc::new(RefCell::new(0.0f32));
        self.0.add_instruction(Instruction::ticking(
            false,
            ticks,
            Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
                let Some(nbt) = p.level.nbt_mut(pos) else { return };
                if step.first {
                    *start.borrow_mut() = crate::kinetics::world::get_f32(nbt, ANGLE);
                }
                let done = if step.total == 0 { 1.0 } else { 1.0 - step.remaining as f32 / step.total as f32 };
                nbt.insert(ANGLE.into(), crate::kinetics::world::f32_tag(*start.borrow() + angle * done));
            }),
        ));
    }
    /// `modifyBlockEntityNBT(..., DeployerBlockEntity.class, nbt -> nbt.put("HeldItem", ...))`.
    pub fn set_deployer_held(self, sel: Selection, stack: Item) {
        self.0.add_once(move |p, host| {
            let s = stack.stack(host);
            for pos in sel.iter() {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    crate::logistics::deployer::set_held(host, nbt, s.as_ref());
                }
            }
        });
    }
    /// The basin's `VisualizedItems`: the output pops out of the basin's top.
    pub fn visualize_basin_output(self, pos: Pos, stack: Item) {
        self.0.add_once(move |p, host| {
            if p.skipping {
                return;
            }
            let Some(s) = stack.stack(host) else { return };
            let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.9, pos[2] as f64 + 0.5];
            for _ in 0..6 {
                let motion = [(p.rng.next_f64() - 0.5) * 0.1, 0.1 + p.rng.next_f64() * 0.05, (p.rng.next_f64() - 0.5) * 0.1];
                let particle = item_particle(at, motion, s.clone(), &mut p.rng);
                p.particles.push(particle);
            }
        });
    }
    /// The millstone's input slot. The port's millstone draws no input, so this does nothing.
    pub fn millstone_input(self, _pos: Pos, _stack: Option<Item>) {}
    /// `WaterWheelBlockEntity.applyMaterialIfValid`. The port's wheel has no material skins
    /// yet, so this does nothing.
    pub fn water_wheel_material(self, _pos: Pos, _stack: Item) {}
    /// `flapFunnel`: `funnel.flap(!outward)`, at the scene's time (`logistics::funnel_flap`).
    pub fn flap_funnel(self, pos: Pos, outward: bool) {
        self.0.add_once(move |p, _host| {
            let time = p.time as i64;
            if let Some(nbt) = p.level.nbt_mut(pos) {
                crate::logistics::funnel_flap::write(nbt, time, !outward);
            }
        });
    }
    /// `instructArm`: the arm's own scenes animate it; here it is left still.
    pub fn instruct_arm(self, _pos: Pos) {}
}

/// The next value of `property` on `state`, in the block's own order.
pub fn cycle(host: &dyn ClientHost, state: &State, property: &str) -> Option<String> {
    let bs = super::level::state_id(host, state)?;
    let current = mod_api::BlockMetadata::property(&host.block_states(), (&bs).into(), property).ok().flatten()?.to_string();
    let def = host.block_states().definition(bs.block())?;
    let prop = def.into_iter().find(|p| p.name == property)?;
    let values: Vec<String> = prop.values.iter().map(|v| v.to_string()).collect();
    let i = values.iter().position(|v| *v == current)?;
    values.get((i + 1) % values.len()).cloned()
}

/// `addBlockDestroyEffects`: a puff of grey specks.
fn destroy_particles(p: &mut Play, pos: Pos) {
    for _ in 0..16 {
        let at = [
            pos[0] as f64 + p.rng.next_f64(),
            pos[1] as f64 + p.rng.next_f64(),
            pos[2] as f64 + p.rng.next_f64(),
        ];
        let v = [(p.rng.next_f64() - 0.5) * 0.15, p.rng.next_f64() * 0.15, (p.rng.next_f64() - 0.5) * 0.15];
        p.particles.push(Particle {
            pos: at,
            prev: at,
            vel: v,
            age: 0,
            life: 10 + (p.rng.next_f64() * 10.0) as i32,
            gravity: 0.04,
            kind: ParticleKind::Dust { argb: 0xFF8A8A8A, size: 0.12 },
        });
    }
}

fn item_particle(at: V3, motion: V3, stack: ItemStack, rng: &mut sim::Rng) -> Particle {
    Particle {
        pos: at,
        prev: at,
        vel: motion,
        age: 0,
        life: (4.0 / (rng.next_f64() * 0.9 + 0.1)) as i32 + 4,
        gravity: 0.04,
        kind: ParticleKind::Item(stack),
    }
}

/// `TextWindowElement.Builder`.
pub struct TextBuilder<'a, 'h> {
    b: &'a mut SceneBuilder<'h>,
    spec: Rc<RefCell<TextSpec>>,
}

impl TextBuilder<'_, '_> {
    pub fn colored(self, p: Palette) -> Self {
        self.spec.borrow_mut().palette = p;
        self
    }
    pub fn point_at(self, v: V3) -> Self {
        self.spec.borrow_mut().point_at = Some(v);
        self
    }
    pub fn place_near_target(self) -> Self {
        self.spec.borrow_mut().near = true;
        self
    }
    pub fn independent(self, y: i32) -> Self {
        let mut s = self.spec.borrow_mut();
        s.point_at = None;
        s.y = y as f32;
        drop(s);
        self
    }
    pub fn independent0(self) -> Self {
        self.independent(0)
    }
    /// `attachKeyFrame`: a lazy keyframe where the text appears.
    pub fn attach_key_frame(self) -> Self {
        self.b.add_lazy_keyframe();
        self
    }
    /// `text`: the scene's next `text_N` line (English is the fallback).
    pub fn text(self, english: &str) -> Self {
        self.b.texts += 1;
        let mut s = self.spec.borrow_mut();
        s.key = format!("create.ponder.{}.text_{}", self.b.script.id, self.b.texts);
        s.fallback = english.to_string();
        drop(s);
        self
    }
    /// `sharedText`: a line every scene shares (`create.ponder.shared.<key>`).
    pub fn shared_text(self, key: &str) -> Self {
        let mut s = self.spec.borrow_mut();
        s.key = format!("create.ponder.shared.{key}");
        s.fallback = key.to_string();
        drop(s);
        self
    }
}

/// `InputWindowElement`'s builder.
pub struct InputBuilder {
    spec: Rc<RefCell<InputSpec>>,
}

impl InputBuilder {
    pub fn right_click(self) -> Self {
        self.spec.borrow_mut().icon = Some(icons::I_RMB);
        self
    }
    pub fn left_click(self) -> Self {
        self.spec.borrow_mut().icon = Some(icons::I_LMB);
        self
    }
    pub fn scroll(self) -> Self {
        self.spec.borrow_mut().icon = Some(icons::I_SCROLL);
        self
    }
    pub fn show_icon(self, icon: Icon) -> Self {
        self.spec.borrow_mut().icon = Some(icon);
        self
    }
    pub fn with_item(self, stack: Item) -> Self {
        self.spec.borrow_mut().item = Some(stack);
        self
    }
    pub fn while_sneaking(self) -> Self {
        self.spec.borrow_mut().key = Some(("ponder.ponder.shared.sneak_and", "Sneak +"));
        self
    }
    #[allow(non_snake_case)]
    pub fn while_ctrl(self) -> Self {
        self.spec.borrow_mut().key = Some(("ponder.ponder.shared.ctrl_and", "Ctrl +"));
        self
    }
}

/// `OverlayInstructions` and `CreateSceneBuilder.OverlayInstructions`.
pub struct Overlay<'a, 'h>(&'a mut SceneBuilder<'h>);

impl<'a, 'h> Overlay<'a, 'h> {
    pub fn show_text(self, duration: i32) -> TextBuilder<'a, 'h> {
        let spec = Rc::new(RefCell::new(TextSpec {
            key: String::new(),
            fallback: String::new(),
            palette: Palette::White,
            point_at: None,
            near: false,
            y: 0.0,
        }));
        let id = self.0.overlay_id();
        let s = Rc::clone(&spec);
        self.0.add_instruction(scene::fade_in_out(duration, id, Rc::new(move |_| OverlayKind::Text(s.borrow().clone()))));
        TextBuilder { b: self.0, spec }
    }
    /// `showOutlineWithText`: the selection outlined, the text pointing at it.
    pub fn show_outline_with_text(self, sel: Selection, duration: i32) -> TextBuilder<'a, 'h> {
        let center = sel.center();
        let slot = 0xA000_0000 + self.0.next_overlay as u64;
        outline_instruction(self.0, Palette::Green, slot, sel, duration);
        Overlay(self.0).show_text(duration).point_at(center).colored(Palette::Green)
    }
    pub fn show_controls(self, at: V3, pointing: Pointing, duration: i32) -> InputBuilder {
        let spec = Rc::new(RefCell::new(InputSpec { at, pointing, icon: None, item: None, key: None }));
        let id = self.0.overlay_id();
        let s = Rc::clone(&spec);
        self.0.add_instruction(scene::fade_in_out(duration, id, Rc::new(move |_| OverlayKind::Input(s.borrow().clone()))));
        InputBuilder { spec }
    }
    /// `chaseBoundingBoxOutline`.
    pub fn chase_bounding_box_outline(self, color: Palette, slot: impl IntoSlot, bb: Aabb, duration: i32) {
        chase(self.0, color.argb(), slot.into_slot(), (bb.min, bb.max), None, duration, 1.0 / 16.0);
    }
    pub fn show_outline(self, color: Palette, slot: impl IntoSlot, sel: Selection, duration: i32) {
        outline_instruction(self.0, color, slot.into_slot(), sel, duration);
    }
    pub fn show_line(self, color: Palette, from: V3, to: V3, duration: i32) {
        line(self.0, color, from, to, duration, 1.0 / 16.0);
    }
    pub fn show_big_line(self, color: Palette, from: V3, to: V3, duration: i32) {
        line(self.0, color, from, to, duration, 1.0 / 8.0);
    }
    /// `showCenteredScrollInput`.
    pub fn show_centered_scroll_input(self, pos: Pos, side: Dir, duration: i32) {
        let at = self.0.util.block_surface(pos, side);
        self.show_scroll_input(at, side, duration);
    }
    /// `showScrollInput`: a value box on `side` at `at`.
    pub fn show_scroll_input(self, at: V3, side: Dir, duration: i32) {
        let (s, q) = (1.0 / 16.0, 1.0 / 4.0);
        let a = side.axis().index();
        let e = [if a == 0 { s } else { q }, if a == 1 { s } else { q }, if a == 2 { s } else { q }];
        highlight(self.0, at, e, duration);
    }
    pub fn show_repeater_scroll_input(self, pos: Pos, duration: i32) {
        let (s, q) = (1.0 / 16.0, 1.0 / 6.0);
        let at = vadd(self.0.util.block_surface(pos, Dir::Down), [0.0, 3.0 / 16.0, 0.0]);
        highlight(self.0, at, [q, s, q], duration);
    }
    pub fn show_filter_slot_input(self, at: V3, duration: i32) {
        highlight(self.0, at, [0.1, 0.1, 0.1], duration);
    }
    pub fn show_filter_slot_input_side(self, at: V3, side: Dir, duration: i32) {
        let n = normal_of(side);
        let at = vadd(at, vscale(n, -3.0 / 128.0));
        let plane = [1.0 - n[0].abs(), 1.0 - n[1].abs(), 1.0 - n[2].abs()];
        highlight(self.0, at, vscale(plane, 11.0 / 128.0), duration);
    }
}

fn outline_instruction(b: &mut SceneBuilder<'_>, color: Palette, slot: Slot, sel: Selection, duration: i32) {
    let edges = sel.outline_edges();
    b.add_instruction(Instruction::ticking(
        false,
        duration,
        Rc::new(move |p: &mut Play, _: &dyn ClientHost, _: Step| {
            p.outline(slot, Shape::Edges(edges.clone()), color.argb(), 1.0 / 16.0);
        }),
    ));
}

fn line(b: &mut SceneBuilder<'_>, color: Palette, from: V3, to: V3, duration: i32, width: f32) {
    let slot = 0xB000_0000 + b.next_overlay as u64;
    b.next_overlay += 1;
    b.add_instruction(Instruction::ticking(
        false,
        duration,
        Rc::new(move |p: &mut Play, _: &dyn ClientHost, _: Step| {
            p.outline(slot, Shape::Line(from, to), color.argb(), width);
        }),
    ));
}

/// `ChaseAABBInstruction`; `start` first shows a box it then grows from.
fn chase(b: &mut SceneBuilder<'_>, argb: u32, slot: Slot, bb: (V3, V3), start: Option<(V3, V3)>, duration: i32, width: f32) {
    b.add_instruction(Instruction::ticking(
        false,
        duration,
        Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
            if step.first
                && let Some((f, t)) = start
            {
                p.outlines.remove(&slot);
                p.outline(slot, Shape::Box { from: f, to: t, prev_from: f, prev_to: t }, argb, width);
            }
            p.outline(slot, Shape::Box { from: bb.0, to: bb.1, prev_from: bb.0, prev_to: bb.1 }, argb, width);
        }),
    ));
}

/// `HighlightValueBoxInstruction`: a white box growing out of a point.
fn highlight(b: &mut SceneBuilder<'_>, at: V3, expand: V3, duration: i32) {
    let slot = 0xC000_0000 + b.next_overlay as u64;
    b.next_overlay += 1;
    let lo = [at[0] - expand[0], at[1] - expand[1], at[2] - expand[2]];
    let hi = [at[0] + expand[0], at[1] + expand[1], at[2] + expand[2]];
    chase(b, 0xFFFFFFFF, slot, (lo, hi), Some((at, at)), duration, 1.0 / 15.0);
}

/// The particle an emitter makes.
#[derive(Clone, Debug)]
pub enum EmitKind {
    Dust { argb: u32, size: f32 },
    Item(Item),
}

/// What `emitParticles` makes each run.
#[derive(Clone, Debug)]
pub enum Emitter {
    /// `Emitter.withinBlockSpace`: anywhere in the anchor's block.
    WithinBlockSpace(EmitKind, V3),
    /// `Emitter.simple`: at the anchor.
    Simple(EmitKind, V3),
}

/// `EffectInstructions` and `CreateSceneBuilder.EffectInstructions`.
pub struct Effects<'a, 'h>(&'a mut SceneBuilder<'h>);

impl Effects<'_, '_> {
    /// `particleEmitterWithinBlockSpace(ItemParticleOption)`.
    pub fn item_emitter_within_block_space(&self, stack: Item, motion: V3) -> Emitter {
        Emitter::WithinBlockSpace(EmitKind::Item(stack), motion)
    }
    pub fn dust_emitter_within_block_space(&self, rgb: u32, motion: V3) -> Emitter {
        Emitter::WithinBlockSpace(EmitKind::Dust { argb: 0xFF000000 | rgb, size: 0.1 }, motion)
    }
    /// `emitParticles`.
    pub fn emit_particles(self, at: V3, emitter: Emitter, runs_per_tick: f32, ticks: i32) {
        self.0.add_instruction(Instruction::ticking(
            false,
            ticks,
            Rc::new(move |p: &mut Play, host: &dyn ClientHost, _: Step| {
                if p.skipping {
                    return;
                }
                let mut runs = runs_per_tick.floor() as i32;
                if p.rng.next_f32() < runs_per_tick.fract() {
                    runs += 1;
                }
                for _ in 0..runs {
                    let (spec, motion, pos) = match &emitter {
                        Emitter::WithinBlockSpace(k, m) => (
                            k.clone(),
                            *m,
                            [
                                at[0].floor() + p.rng.next_f64(),
                                at[1].floor() + p.rng.next_f64(),
                                at[2].floor() + p.rng.next_f64(),
                            ],
                        ),
                        Emitter::Simple(k, m) => (k.clone(), *m, at),
                    };
                    let kind = match spec {
                        EmitKind::Dust { argb, size } => ParticleKind::Dust { argb, size },
                        EmitKind::Item(i) => match i.stack(host) {
                            Some(s) => ParticleKind::Item(s),
                            None => continue,
                        },
                    };
                    let (life, gravity) = match kind {
                        ParticleKind::Item(_) => ((4.0 / (p.rng.next_f64() * 0.9 + 0.1)) as i32 + 4, 0.04),
                        _ => ((8.0 / (p.rng.next_f64() * 0.8 + 0.2)) as i32, -0.004),
                    };
                    p.particles.push(Particle { pos, prev: pos, vel: motion, age: 0, life, gravity, kind });
                }
            }),
        ));
    }
    /// `indicateRedstone`: red dust in the block for two ticks.
    pub fn indicate_redstone(self, pos: Pos) {
        let at = self.0.util.center_of(pos);
        let e = self.dust_emitter_within_block_space(0xFF0000, [0.0; 3]);
        Effects(self.0).emit_particles(at, e, 10.0, 2);
    }
    /// `indicateSuccess`: green dust.
    pub fn indicate_success(self, pos: Pos) {
        let at = self.0.util.center_of(pos);
        let e = self.dust_emitter_within_block_space(0x80FFAA, [0.0; 3]);
        Effects(self.0).emit_particles(at, e, 10.0, 2);
    }
    /// `rotationSpeedIndicator`: specks circling the block's axis in its speed's colour.
    pub fn rotation_speed_indicator(self, pos: Pos) {
        rotation_indicator(self.0, pos, false);
    }
    /// `rotationDirectionIndicator`: orange one way, blue the other.
    pub fn rotation_direction_indicator(self, pos: Pos) {
        rotation_indicator(self.0, pos, true);
    }
    /// `superGlue` (`SuperGlueItem.spawnParticles`): slime ball crumbs fly out across the
    /// glued face, 40 over a full face, else 15 in a ring of about a quarter block.
    pub fn super_glue(self, pos: Pos, side: Dir, full: bool) {
        self.0.add_once(move |p, host| {
            if p.skipping {
                return;
            }
            let Some(stack) = item("minecraft:slime_ball").stack(host) else { return };
            let n = normal_of(side);
            let face = [pos[0] as f64 + 0.5 + n[0] * 0.5, pos[1] as f64 + 0.5 + n[1] * 0.5, pos[2] as f64 + 0.5 + n[2] * 0.5];
            let distance = if full { 1.0 } else { 0.25 + 0.25 * (p.rng.next_f64() - 0.5) };
            // `VecHelper.axisAlingedPlaneOf`: 1 on the two axes across the face.
            let plane = [(1.0 - n[0].abs()) * distance, (1.0 - n[1].abs()) * distance, (1.0 - n[2].abs()) * distance];
            let axis = (0..3).find(|i| n[*i] != 0.0).unwrap_or(1);
            for _ in 0..if full { 40 } else { 15 } {
                // `VecHelper.rotate(plane, 360 * random, axis)`.
                let (sin, cos) = (360.0 * p.rng.next_f64()).to_radians().sin_cos();
                let mut o = plane;
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                let (ua, ub) = (plane[a], plane[b]);
                o[a] = ua * cos - ub * sin;
                o[b] = ua * sin + ub * cos;
                o[axis] = 0.0;
                let len = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt().max(1e-9);
                let motion = [o[0] / len * 0.0625, o[1] / len * 0.0625, o[2] / len * 0.0625];
                if full {
                    o = o.map(|v| v.clamp(-0.5, 0.5));
                }
                let particle = item_particle(vadd(face, o), motion, stack.clone(), &mut p.rng);
                p.particles.push(particle);
            }
        });
    }
}

fn rotation_indicator(b: &mut SceneBuilder<'_>, pos: Pos, direction: bool) {
    b.add_once(move |p, host| {
        if p.skipping {
            return;
        }
        let Some(block) = p.level.get(pos) else { return };
        let Some(bs) = super::level::state_id(host, &block.state) else { return };
        let Some(desc) = crate::kinetics::world::describe_state(host, bs) else { return };
        let speed = block.nbt.as_ref().map(|n| crate::kinetics::world::get_f32(n, crate::kinetics::world::SPEED)).unwrap_or(0.0);
        let rgb = if direction {
            if speed > 0.0 { 0xEB5E0B } else { 0x1687A7 }
        } else {
            sim::speed_color(speed)
        };
        let level = speed.abs();
        let particle_speed = if level == 0.0 {
            0.0
        } else if level < 30.0 {
            10.0
        } else if level < 100.0 {
            20.0
        } else {
            30.0
        } * speed.signum() as f64;
        let radius = if desc.is_large_cog() { 1.125 } else { 0.625 };
        let center = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        let axis = desc.axis.index();
        for _ in 0..20 {
            let angle = p.rng.next_f64() * 360.0;
            let at = sim::orbit_point(center, axis, radius, angle);
            p.particles.push(Particle {
                pos: at,
                prev: at,
                vel: [0.0; 3],
                age: 0,
                life: 20,
                gravity: 0.0,
                kind: ParticleKind::Orbit {
                    center,
                    axis,
                    radius,
                    degrees_per_tick: particle_speed * 0.5,
                    angle,
                    argb: 0xFF000000 | rgb,
                },
            });
        }
    });
}

/// `SpecialInstructions`.
pub struct Special<'a, 'h>(&'a mut SceneBuilder<'h>);

impl Special<'_, '_> {
    /// `createBirb`.
    pub fn create_birb(self, at: V3, pose: ParrotPose) -> Link {
        let link = self.0.link();
        self.0.add_instruction(Instruction::ticking(
            false,
            10,
            Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
                if step.first {
                    p.entities.insert(link, Entity { pos: at, prev: at, vel: [0.0; 3], kind: EntityKind::Parrot { pose, flap: 0.0 } });
                }
            }),
        ));
        link
    }
    /// `moveParrot`: the bird flies by `offset` over `ticks`.
    pub fn move_parrot(self, link: Link, offset: V3, ticks: i32) {
        self.0.add_instruction(Instruction::ticking(
            false,
            ticks,
            Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
                let Some(e) = p.entities.get_mut(&link) else { return };
                if step.remaining == 0 {
                    e.vel = [0.0; 3];
                    return;
                }
                let per = vscale(offset, 1.0 / step.total.max(1) as f64);
                e.vel = per;
                e.pos = vadd(e.pos, per);
            }),
        ));
    }
    pub fn change_birb_pose(self, link: Link, pose: ParrotPose) {
        self.0.add_once(move |p, _| {
            if let Some(Entity { kind: EntityKind::Parrot { pose: old, .. }, .. }) = p.entities.get_mut(&link) {
                *old = pose;
            }
        });
    }
    /// `movePointOfInterest`.
    pub fn move_point_of_interest(self, pos: Pos) {
        let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        self.0.add_once(move |p, _| p.poi_target = at);
    }
    pub fn move_point_of_interest_to(self, at: V3) {
        self.0.add_once(move |p, _| p.poi_target = at);
    }
    /// `hideElement` for an entity element.
    pub fn hide_element(self, link: Link, _to: Dir) {
        self.0.add_once(move |p, _| {
            p.entities.remove(&link);
        });
    }
}

// ---- P4a: verbs the arm, deployer, pulley, crafter, filter and fan scenes need ----

/// An `AnimateBlockEntityInstruction`: from the value `get` reads at its first tick, `delta`
/// more over `ticks`, written each tick by `set`.
fn animate_be(
    b: &mut SceneBuilder<'_>,
    pos: Pos,
    delta: f32,
    ticks: i32,
    get: fn(&Compound) -> f32,
    set: fn(&dyn ClientHost, &mut Compound, f32),
) {
    let start = Rc::new(RefCell::new(0.0f32));
    b.add_instruction(Instruction::ticking(
        false,
        ticks,
        Rc::new(move |p: &mut Play, host: &dyn ClientHost, step: Step| {
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            if step.first {
                *start.borrow_mut() = get(nbt);
            }
            let done = if step.total == 0 { 1.0 } else { 1.0 - step.remaining as f32 / step.total as f32 };
            set(host, nbt, *start.borrow() + delta * done);
        }),
    ));
}

/// The deployer's scene offset (`animatedOffset`), kept beside the fields its renderer reads.
const DEPLOYER_OFFSET: &str = "PonderOffset";

impl World<'_, '_> {
    /// `moveDeployer`: the hand moves `distance` blocks out (negative: back) over `ticks`. The
    /// port's renderer draws the hand from `State`/`Reach`, so the offset is written as a fully
    /// expanded deployer whose reach puts the hand there.
    pub fn move_deployer(self, pos: Pos, distance: f32, ticks: i32) {
        use crate::logistics::deployer;
        animate_be(
            self.0,
            pos,
            distance,
            ticks,
            |nbt| crate::kinetics::world::get_f32(nbt, DEPLOYER_OFFSET),
            |host, nbt, v| {
                let hand = if deployer::punching(nbt) {
                    3.0 / 16.0
                } else if deployer::held(host, nbt).is_none() {
                    0.0
                } else {
                    4.0 / 16.0
                };
                nbt.insert(DEPLOYER_OFFSET.into(), crate::kinetics::world::f32_tag(v));
                let expanded = v > 1e-3;
                let state = if expanded { "EXPANDING" } else { "WAITING" };
                nbt.insert(deployer::STATE.into(), mod_api::Tag::String(state.into()));
                nbt.insert(deployer::TIMER.into(), mod_api::Tag::Int(0));
                nbt.insert(deployer::REACH.into(), crate::kinetics::world::f32_tag((v - hand).max(0.0)));
            },
        );
    }
    /// `movePulley`: the rope pulley's `Offset` grows by `distance` over `ticks`.
    pub fn move_pulley(self, pos: Pos, distance: f32, ticks: i32) {
        use crate::contraptions::pulley::OFFSET;
        animate_be(
            self.0,
            pos,
            distance,
            ticks,
            |nbt| crate::kinetics::world::get_f32(nbt, OFFSET),
            |_, nbt, v| {
                nbt.insert(OFFSET.into(), crate::kinetics::world::f32_tag(v));
                // The port's renderer draws the rope and magnet only while the pulley runs.
                nbt.insert(crate::contraptions::pulley::RUNNING.into(), crate::kinetics::world::bool_tag(v > 0.0));
            },
        );
    }
    /// `instructArm(pos, phase, held, index)`: the arm's renderer animates towards the new target.
    pub fn instruct_arm_to(self, pos: Pos, phase: &'static str, held: Option<Item>, index: i32) {
        use crate::logistics::arm;
        self.0.add_once(move |p, host| {
            let stack = held.as_ref().and_then(|s| s.stack(host));
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            nbt.insert(arm::PHASE.into(), mod_api::Tag::String(phase.into()));
            let tag = stack.and_then(|s| s.to_nbt(host)).unwrap_or_default();
            nbt.insert(arm::HELD.into(), mod_api::Tag::Compound(tag));
            nbt.insert(arm::INDEX.into(), mod_api::Tag::Int(index));
            nbt.insert(arm::PROGRESS.into(), crate::kinetics::world::f32_tag(0.0));
        });
    }
    /// `setFilterData`: the block entity's `Filter` stack.
    pub fn set_filter_data(self, sel: Selection, stack: Item) {
        self.0.add_once(move |p, host| {
            let tag = stack.stack(host).and_then(|s| s.to_nbt(host)).unwrap_or_default();
            for pos in sel.iter() {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    nbt.insert(crate::logistics::filter::FILTER.into(), mod_api::Tag::Compound(tag.clone()));
                }
            }
        });
    }
    /// `modifyBlockEntity(pos, MechanicalCrafterBlockEntity.class, c -> c.getInventory().insertItem(0, s, false))`.
    pub fn crafter_insert(self, pos: Pos, stack: Item) {
        self.0.add_once(move |p, host| {
            let Some(c) = stack.stack(host).and_then(|s| s.to_nbt(host)) else { return };
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            let mut c = c;
            c.insert("Slot".into(), mod_api::Tag::Int(0));
            let mut inv = Compound::new();
            inv.insert("Items".into(), mod_api::Tag::List(vec![mod_api::Tag::Compound(c)]));
            inv.insert("Size".into(), mod_api::Tag::Int(1));
            nbt.insert(crate::processing::crafter::INVENTORY.into(), mod_api::Tag::Compound(inv));
        });
    }
    /// `setCraftingResult`: the scene's crafters don't run a recipe here, so this does nothing.
    pub fn set_crafting_result(self, _pos: Pos, _stack: Item) {}
    /// `connectCrafterInvs`: `ConnectedInputHandler.toggleConnection` on the scene's crafters,
    /// whose joined faces then show (`logistics::more::crafter_ct`).
    pub fn connect_crafter_invs(self, a: Pos, b: Pos) {
        self.0.add_once(move |p, _| {
            crate::logistics::more::crafter_ct::toggle_scene(&mut p.level, a, b);
        });
    }
    /// `modifyEntity(link, e -> e.setDeltaMovement(v))`.
    pub fn set_entity_motion(self, link: Link, motion: V3) {
        self.0.add_once(move |p, _| {
            if let Some(e) = p.entities.get_mut(&link) {
                e.vel = motion;
            }
        });
    }
    /// `modifyEntities(ItemEntity.class, e -> e.setItem(stack))`.
    pub fn change_item_entities_to(self, stack: Item) {
        self.0.add_once(move |p, host| {
            let Some(s) = stack.stack(host) else { return };
            for e in p.entities.values_mut() {
                if let EntityKind::Item { stack, .. } = &mut e.kind {
                    *stack = s.clone();
                }
            }
        });
    }
    /// `showIndependentSection(sel, null)`: fades in where it stands.
    pub fn show_independent_section_in_place(self, sel: Selection) -> Link {
        let link = self.0.link();
        self.0.add_instruction(scene::display_section(15, None, sel, None, link));
        link
    }
    /// `hideIndependentSection(link, null)`: fades out where it stands.
    pub fn hide_independent_section_in_place(self, link: Link) {
        self.0.add_instruction(scene::fade_out_section(15, None, link));
    }
    /// `SidedFilteringBehaviour.setFilter(side, stack)` on a brass tunnel: its `Filters` entry.
    pub fn set_tunnel_filter(self, pos: Pos, side: Dir, stack: Option<Item>) {
        self.0.add_once(move |p, host| {
            let tag = stack.as_ref().and_then(|s| s.stack(host)).and_then(|s| s.to_nbt(host)).unwrap_or_default();
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            let mut list = match nbt.get(&"Filters".into()) {
                Some(mod_api::Tag::List(l)) => l.clone(),
                _ => Vec::new(),
            };
            let s = side.index() as i32;
            list.retain(|t| !matches!(t, mod_api::Tag::Compound(c) if crate::kinetics::world::get_i32(c, "Side") == s));
            let mut entry = Compound::new();
            entry.insert("Side".into(), mod_api::Tag::Int(s));
            entry.insert(crate::logistics::filter::FILTER.into(), mod_api::Tag::Compound(tag));
            list.push(mod_api::Tag::Compound(entry));
            nbt.insert("Filters".into(), mod_api::Tag::List(list));
        });
    }
    /// `nbt.put("HeldItem", ItemStack.EMPTY...)` on deployers: the hand empties.
    pub fn clear_deployer_held(self, sel: Selection) {
        self.0.add_once(move |p, host| {
            for pos in sel.iter() {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    crate::logistics::deployer::set_held(host, nbt, None);
                }
            }
        });
    }
    /// The depot's held stack replaced (`nbt.put("HeldItem", new TransportedItemStack(s))`).
    pub fn set_depot_item(self, pos: Pos, stack: Item) {
        self.0.add_once(move |p, host| {
            let s = stack.stack(host);
            sim::set_depot_held(p, host, pos, s);
        });
    }
}

impl Special<'_, '_> {
    /// `rotateParrot`: the port's parrot has no turn of its own; does nothing.
    pub fn rotate_parrot(self, _link: Link, _x: f64, _y: f64, _z: f64, _ticks: i32) {}
}

impl Effects<'_, '_> {
    /// `createRedstoneParticles(pos, color, amount)`: coloured dust in the block.
    pub fn create_redstone_particles(self, pos: Pos, rgb: u32, amount: i32) {
        let at = self.0.util.center_of(pos);
        let e = self.dust_emitter_within_block_space(rgb, [0.0; 3]);
        Effects(self.0).emit_particles(at, e, amount as f32, 1);
    }
}

/// `simpleParticleEmitter(ParticleTypes.<kind>, motion)`, as dust of the particle's colour.
pub fn simple_particle(kind: &str, motion: V3) -> Emitter {
    let (argb, size) = match kind {
        "large_smoke" => (0xFF3A3A3A, 0.3),
        "smoke" | "campfire_cosy_smoke" => (0xFF5A5A5A, 0.18),
        "spit" | "cloud" | "poof" => (0xFFF0F0F0, 0.12),
        "flame" | "lava" => (0xFFFF9020, 0.1),
        "bubble" | "bubble_pop" | "splash" | "dripping_water" => (0xFF4060E0, 0.08),
        _ => (0xFFC0C0C0, 0.1),
    };
    Emitter::Simple(EmitKind::Dust { argb, size }, motion)
}

/// An element link used as an outline's slot (Java passes the link object itself).
impl IntoSlot for Link {
    fn into_slot(self) -> Slot {
        hash_slot(&("link", self))
    }
}

/// A box used as an outline's slot.
impl IntoSlot for Aabb {
    fn into_slot(self) -> Slot {
        hash_slot(&(self.min.map(f64::to_bits), self.max.map(f64::to_bits)))
    }
}

// P4b verbs (fluid, high logistics, redstone and display scenes).

/// `simpleParticleEmitter(FluidFX.getFluidParticle(fluid), motion)`: drops of the fluid's tint.
pub fn fluid_particle(argb: u32, motion: V3) -> Emitter {
    Emitter::Simple(EmitKind::Dust { argb, size: 0.08 }, motion)
}

/// `VecHelper.offsetRandomly(Vec3.ZERO, random, r)`, from the run index (scenes replay the same).
pub fn jitter(i: i32, r: f64) -> V3 {
    let h = |k: i32| {
        let x = (i.wrapping_mul(73_856_093) ^ k.wrapping_mul(19_349_663)) as u32;
        let x = x.wrapping_mul(0x9E37_79B9) >> 8;
        (x as f64 / (1u32 << 24) as f64 - 0.5) * 2.0 * r
    };
    [h(1), h(2), h(3)]
}

impl World<'_, '_> {
    /// A fluid tank's (or spout's, drain's, pipe's) `Fluids` list: the first tank holds `amount`
    /// mB of `fluid` (empty when the amount is 0). `key` is the block entity's tank key.
    pub fn set_fluid(self, sel: Selection, key: &'static str, fluid: &'static str, amount: i32) {
        self.0.add_once(move |p, _| {
            let mut c = Compound::new();
            if amount > 0 {
                c.insert("id".into(), mod_api::Tag::String(fluid.into()));
                c.insert("amount".into(), mod_api::Tag::Int(amount));
            }
            for pos in sel.iter() {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    nbt.insert(key.into(), mod_api::Tag::List(vec![mod_api::Tag::Compound(c.clone())]));
                }
            }
        });
    }
    /// The amount in the first tank changes by `delta` mB over `ticks` (`getTankInventory().fill/drain`
    /// each tick).
    pub fn animate_fluid(self, pos: Pos, key: &'static str, fluid: &'static str, delta: f32, ticks: i32) {
        let start = Rc::new(RefCell::new(0.0f32));
        self.0.add_instruction(Instruction::ticking(
            false,
            ticks,
            Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
                let Some(nbt) = p.level.nbt_mut(pos) else { return };
                let current = match nbt.get(&key.into()) {
                    Some(mod_api::Tag::List(l)) => match l.first() {
                        Some(mod_api::Tag::Compound(c)) => Some(c.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if step.first {
                    *start.borrow_mut() =
                        current.as_ref().map_or(0.0, |c| crate::kinetics::world::get_i32(c, "amount") as f32);
                }
                let done = if step.total == 0 { 1.0 } else { 1.0 - step.remaining as f32 / step.total as f32 };
                let v = *start.borrow() + delta * done;
                let mut c = Compound::new();
                if v >= 1.0 {
                    // The fluid already in the tank stays; `fluid` fills an empty one.
                    let id = current
                        .as_ref()
                        .and_then(|c| c.get(&"id".into()).cloned())
                        .unwrap_or(mod_api::Tag::String(fluid.into()));
                    c.insert("id".into(), id);
                    c.insert("amount".into(), mod_api::Tag::Int(v as i32));
                }
                nbt.insert(key.into(), mod_api::Tag::List(vec![mod_api::Tag::Compound(c)]));
            }),
        ));
    }
    /// `modifyBlockEntity(pos, X.class, be -> ...)` for a stack field: `key` holds the stack (empty
    /// removes it).
    pub fn set_be_stack(self, sel: Selection, key: &'static str, stack: Option<Item>) {
        self.0.add_once(move |p, host| {
            let tag = stack.as_ref().and_then(|s| s.stack(host)).and_then(|s| s.to_nbt(host));
            for pos in sel.iter() {
                let Some(nbt) = p.level.nbt_mut(pos) else { continue };
                match &tag {
                    Some(t) => {
                        nbt.insert(key.into(), mod_api::Tag::Compound(t.clone()));
                    }
                    None => {
                        nbt.remove(&key.into());
                    }
                }
            }
        });
    }
}

impl World<'_, '_> {
    /// Create's scene files keep a tank's fluid as `TankContent` (`FluidTankBlockEntity`,
    /// `SmartFluidTankBehaviour.TankSegment`) and a smart tank list as `<Type>Tanks`; the port's
    /// blocks read `Fluids`. Copies them over for every block in the scene.
    pub fn import_create_fluids(self) {
        self.0.add_once(|p, _| {
            let found: Vec<(Pos, Vec<mod_api::Tag>)> = p
                .level
                .blocks
                .iter()
                .filter_map(|(pos, b)| {
                    let nbt = b.nbt.as_ref()?;
                    if nbt.get(&"Fluids".into()).is_some() {
                        return None;
                    }
                    if let Some(mod_api::Tag::Compound(c)) = nbt.get(&"TankContent".into()) {
                        return Some((*pos, vec![mod_api::Tag::Compound(c.clone())]));
                    }
                    for key in ["InputTanks", "OutputTanks", "Tanks"] {
                        if let Some(mod_api::Tag::List(l)) = nbt.get(&key.into()) {
                            let tanks = l
                                .iter()
                                .map(|t| match t {
                                    mod_api::Tag::Compound(c) => match c.get(&"TankContent".into()) {
                                        Some(mod_api::Tag::Compound(f)) => mod_api::Tag::Compound(f.clone()),
                                        _ => mod_api::Tag::Compound(Compound::new()),
                                    },
                                    _ => mod_api::Tag::Compound(Compound::new()),
                                })
                                .collect();
                            return Some((*pos, tanks));
                        }
                    }
                    None
                })
                .collect();
            for (pos, tanks) in found {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    nbt.insert("Fluids".into(), mod_api::Tag::List(tanks));
                }
            }
        });
    }
    /// `propagatePipeChange`: the port's scene pipes draw no flow, so this does nothing.
    pub fn propagate_pipe_change(self, _pos: Pos) {}
    /// The amount in the first tank changes by `delta` mB at once (`fill` / `drain` on its tank).
    pub fn add_fluid(self, pos: Pos, key: &'static str, fluid: &'static str, delta: f32) {
        self.animate_fluid(pos, key, fluid, delta, 1);
    }
}

impl Aabb {
    /// `AABB.move(Vec3)`.
    pub fn move_v(self, v: V3) -> Aabb {
        self.move_by(v[0], v[1], v[2])
    }
}

/// `s.setValue(key, s.getValue(key).getOpposite())` for a direction property.
pub fn flip_dir(s: &mut State, key: &str) {
    let flipped = match s.get(key) {
        Some("north") => "south",
        Some("south") => "north",
        Some("east") => "west",
        Some("west") => "east",
        Some("up") => "down",
        Some("down") => "up",
        _ => return,
    };
    s.set(key, flipped);
}

/// `FluidPipeBlock.getAxisState(axis)`: a straight pipe open along `axis`.
pub fn pipe_axis_state(axis: &str) -> State {
    let mut s = State::new("create:fluid_pipe");
    for (d, a) in [("north", "z"), ("south", "z"), ("east", "x"), ("west", "x"), ("up", "y"), ("down", "y")] {
        s = s.with(d, if a == axis { "true" } else { "false" });
    }
    s
}

impl World<'_, '_> {
    /// The hose pulley runs for `ticks` at the scene speed whose `convertToLinear` step is
    /// `delta / ticks` blocks a tick (`HosePulleyBlockEntity.tick`): `HoseOffset` moves by
    /// `delta`, held between 0 and `max` (the hose stops above the first solid block). Ponder
    /// ticks the pulley in its level; the port's scenes don't tick block entities.
    pub fn move_hose(self, pos: Pos, delta: f32, ticks: i32, max: f32) {
        use crate::fluids::hose::{MOVING, OFFSET};
        let start = Rc::new(RefCell::new(None::<f32>));
        self.0.add_instruction(Instruction::ticking(
            false,
            ticks,
            Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
                let Some(nbt) = p.level.nbt_mut(pos) else { return };
                if step.first {
                    let from = match nbt.get(&OFFSET.into()) {
                        Some(_) => crate::kinetics::world::get_f32(nbt, OFFSET),
                        // Create's `Offset` (`LerpedFloat.writeNBT`), as the scene file has it.
                        None => match nbt.get(&"Offset".into()) {
                            Some(mod_api::Tag::Compound(c)) => crate::kinetics::world::get_f32(c, "Value"),
                            _ => 0.0,
                        },
                    };
                    *start.borrow_mut() = Some(from);
                }
                let done = if step.total == 0 { 1.0 } else { 1.0 - step.remaining as f32 / step.total as f32 };
                let v = (start.borrow().unwrap_or(0.0) + delta * done).clamp(0.0, max);
                nbt.insert(OFFSET.into(), crate::kinetics::world::f32_tag(v));
                nbt.insert(MOVING.into(), crate::kinetics::world::bool_tag(step.remaining > 0));
            }),
        ));
    }
}

impl World<'_, '_> {
    /// `toggleControls`: the train controls' lever. The port's controls draw no lever state
    /// in scenes, so this does nothing.
    pub fn toggle_controls(self, _pos: Pos) {}
    /// `animateBogey`: the bogey's wheels turn as it moves `distance`. The port's bogey has no
    /// wheel angle in its data, so this does nothing.
    pub fn animate_bogey(self, _pos: Pos, _distance: f32, _ticks: i32) {}
    /// `animateTrainStation`: the station's flag. Not drawn by the port's station, so nothing.
    pub fn animate_train_station(self, _pos: Pos, _arriving: bool) {}
}

impl Special<'_, '_> {
    /// `conductorBirb`: the parrot wears the conductor's cap. The scene parrot has no cap here.
    pub fn conductor_birb(self, _link: Link, _cap: bool) {}
}

impl World<'_, '_> {
    /// `PonderHilo.packagerCreate` / `packagerUnpack`: the tray runs its 20 tick animation from
    /// now (`HorizonAnimStart`, the scene time), outward with `box` held, or inward with `box`
    /// as the package going in (`previouslyUnwrapped`).
    pub fn packager_animate(self, pos: Pos, stack: Item, inward: bool) {
        self.0.add_once(move |p, host| {
            let time = p.time as i64;
            let tag = crate::packages::boxes::package::save(host, stack.stack(host).as_ref());
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            nbt.insert("AnimationTicks".into(), mod_api::Tag::Int(20));
            nbt.insert("AnimationInward".into(), mod_api::Tag::Byte(inward as i8));
            nbt.insert(crate::packages::boxes::packager::ANIM_START.into(), mod_api::Tag::Long(time));
            nbt.insert(if inward { "InsertedBox" } else { "HeldBox" }.into(), tag);
        });
    }
    /// `PonderHilo.packagerClear`: `heldBox = ItemStack.EMPTY`.
    pub fn packager_clear(self, pos: Pos) {
        self.0.add_once(move |p, _| {
            if let Some(nbt) = p.level.nbt_mut(pos) {
                nbt.insert("HeldBox".into(), mod_api::Tag::Compound(Compound::new()));
            }
        });
    }
    /// `FrogportBlockEntity.startAnimation(box, deposit)`, at the scene's time.
    pub fn frogport_animate(self, pos: Pos, stack: Item, deposit: bool) {
        use crate::packages::conveyor::port;
        self.0.add_once(move |p, host| {
            let time = p.time as i64;
            let item = stack.stack(host).and_then(|s| s.to_nbt(host)).unwrap_or_default();
            let Some(nbt) = p.level.nbt_mut(pos) else { return };
            nbt.insert(port::ANIM.into(), mod_api::Tag::Long(time));
            nbt.insert(port::ANIMATED.into(), mod_api::Tag::Compound(item));
            nbt.insert(port::DEPOSIT.into(), crate::kinetics::world::bool_tag(deposit));
        });
    }
    /// `FrogAndConveyorScenes.connection`: both conveyors gain (or lose) the chain between them.
    pub fn chain_connection(self, a: Pos, b: Pos, connect: bool) {
        use crate::packages::conveyor::chain;
        self.0.add_once(move |p, _| {
            for (from, to) in [(a, b), (b, a)] {
                let rel = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
                let Some(nbt) = p.level.nbt_mut(from) else { continue };
                let mut list = chain::connections(nbt);
                list.retain(|c| *c != rel);
                if connect {
                    list.push(rel);
                }
                nbt.insert(chain::CONNECTIONS.into(), mod_api::Tag::List(list.into_iter().map(chain::pos_tag).collect()));
            }
        });
    }
    /// `flashDisplayLink`: the link's glow. The port's display link draws no glow in scenes,
    /// so this does nothing; `link_effect` adds the WiFi particle.
    pub fn flash_display_link(self, _pos: Pos) {}
}

impl Effects<'_, '_> {
    /// `PonderHilo.linkEffect` / `requesterEffect`: the `WiFiParticle` over the block, drawn as
    /// a short burst of pale blue specks.
    pub fn wifi_particle(self, pos: Pos) {
        let at = self.0.util.center_of(pos);
        let e = Emitter::WithinBlockSpace(EmitKind::Dust { argb: 0xFF9FD8FF, size: 0.06 }, [0.0, 0.02, 0.0]);
        Effects(self.0).emit_particles(at, e, 6.0, 1);
    }
}

impl World<'_, '_> {
    /// The weighted ejector's `State` set now (`NBTHelper.writeEnum(nbt, "State", ...)`), with
    /// the scene time the lid's drawing counts from (`HorizonLidTime`).
    pub fn ejector_state(self, sel: Selection, state: &'static str) {
        use crate::logistics::more::ejector::{LID_TIME, STATE};
        self.0.add_once(move |p, _| {
            let time = p.time as i64;
            for pos in sel.iter() {
                if let Some(nbt) = p.level.nbt_mut(pos) {
                    nbt.insert(STATE.into(), mod_api::Tag::String(state.into()));
                    nbt.insert(LID_TIME.into(), mod_api::Tag::Long(time));
                }
            }
        });
    }
    /// `EjectorBlockEntity.activateDeferred`: the lid flips up (`LAUNCHING`), and a tick later it
    /// winds back down (`RETRACTING`), as the ejector's tick does. Items in the ejector aren't
    /// thrown here (Ponder's level ticks the ejector; the port's scenes don't).
    pub fn ejector_activate(self, pos: Pos) {
        use crate::logistics::more::ejector::{LID_TIME, STATE};
        self.0.add_instruction(Instruction::ticking(
            false,
            2,
            Rc::new(move |p: &mut Play, _: &dyn ClientHost, step: Step| {
                let time = p.time as i64;
                let Some(nbt) = p.level.nbt_mut(pos) else { return };
                let state = if step.first { "LAUNCHING" } else if step.remaining == 0 { "RETRACTING" } else { return };
                nbt.insert(STATE.into(), mod_api::Tag::String(state.into()));
                nbt.insert(LID_TIME.into(), mod_api::Tag::Long(time));
            }),
        ));
    }
}

impl World<'_, '_> {
    /// `setDisplayBoardText`: `FlapDisplayBlockEntity.applyTextManually(line, text)`. The port
    /// has no display board drawing yet (R3), so the text isn't shown; the scene still plays.
    pub fn set_display_board_text(self, _pos: Pos, _line: i32, _text: &str) {}
    /// `dyeDisplayBoard`: `setColour(line, color)`. Not drawn yet, as above.
    pub fn dye_display_board(self, _pos: Pos, _line: i32, _color: &str) {}
}
