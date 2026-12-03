//! Super glue (`SuperGlueEntity`, `SuperGlueSelectionHandler`): a box of blocks that move
//! together. Create keeps each glued area as an entity; the port keeps them per level in the
//! world's mod data (`horizon-mod-data/create/glue.txt`), made by the super glue item: a click
//! on one corner block, then on the other (at most 24 blocks apart, `SuperGlueSelectionHelper`).
//! A contraption takes the areas holding any block it carries and puts them back moved and
//! turned with its blocks.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{Compound, DisassemblyReport, InteractionResult, ServerHost, Tag};

/// `SuperGlueSelectionHandler`'s reach.
pub const MAX_SPAN: i32 = 24;
const FILE: &str = "glue.txt";
const KEY: &str = "HorizonGlue";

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

/// The glued areas of every level, by dimension, read from the world once.
#[derive(Default)]
pub struct Glues {
    areas: Mutex<Option<HashMap<String, Vec<Glue>>>>,
    clicks: Mutex<HashMap<u128, (String, [i32; 3])>>,
}

fn parse(text: &str) -> HashMap<String, Vec<Glue>> {
    let mut out: HashMap<String, Vec<Glue>> = HashMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 7 {
            continue;
        }
        let n: Vec<i32> = parts[1..].iter().filter_map(|p| p.parse().ok()).collect();
        if n.len() == 6 {
            out.entry(parts[0].to_owned())
                .or_default()
                .push(Glue::new([n[0], n[1], n[2]], [n[3], n[4], n[5]]));
        }
    }
    out
}

impl Glues {
    fn with<R>(
        &self,
        host: &dyn ServerHost,
        f: impl FnOnce(&mut HashMap<String, Vec<Glue>>) -> R,
    ) -> R {
        let mut areas = self.areas.lock().unwrap();
        let map = areas.get_or_insert_with(|| {
            mod_api::ConfigPath::new(FILE)
                .ok()
                .and_then(|p| host.world_data_files().read(&p).ok())
                .map(|b| parse(&String::from_utf8_lossy(&b)))
                .unwrap_or_default()
        });
        f(map)
    }

    /// The level's glued areas as `glue_view` sends them.
    pub fn encoded(&self, host: &dyn ServerHost, dimension: &str) -> String {
        self.of(host, dimension)
            .iter()
            .map(|g| {
                format!(
                    "{} {} {} {} {} {}",
                    g.lo[0], g.lo[1], g.lo[2], g.hi[0], g.hi[1], g.hi[2]
                )
            })
            .collect::<Vec<_>>()
            .join(";")
    }

    fn save(&self, host: &dyn ServerHost) {
        super::glue_view::changed();
        let text = self.with(host, |map| {
            let mut s = String::new();
            for (dim, list) in map.iter() {
                for g in list {
                    s.push_str(&format!(
                        "{dim} {} {} {} {} {} {}\n",
                        g.lo[0], g.lo[1], g.lo[2], g.hi[0], g.hi[1], g.hi[2]
                    ));
                }
            }
            s
        });
        if let Ok(p) = mod_api::ConfigPath::new(FILE) {
            let _ = host.world_data_files().write(&p, text.as_bytes());
        }
    }

    pub fn of(&self, host: &dyn ServerHost, dimension: &str) -> Vec<Glue> {
        self.with(host, |m| m.get(dimension).cloned().unwrap_or_default())
    }

    pub fn add(&self, host: &dyn ServerHost, dimension: &str, glue: Glue) {
        self.with(host, |m| {
            m.entry(dimension.to_owned()).or_default().push(glue)
        });
        self.save(host);
    }

    /// Takes the areas holding any of `blocks` into `nbt`, relative to `anchor`.
    pub fn take(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        blocks: &[[i32; 3]],
        anchor: [i32; 3],
        nbt: &mut Compound,
    ) {
        self.take_as(host, dimension, blocks, anchor, nbt, KEY);
    }

    /// `take` under its own key (a controller with two structures: the clockwork bearing).
    pub fn take_as(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        blocks: &[[i32; 3]],
        anchor: [i32; 3],
        nbt: &mut Compound,
        key: &str,
    ) {
        let taken = self.with(host, |m| {
            let list = m.entry(dimension.to_owned()).or_default();
            let (taken, kept): (Vec<Glue>, Vec<Glue>) = list
                .iter()
                .partition(|g| blocks.iter().any(|b| g.contains(*b)));
            *list = kept;
            taken
        });
        if taken.is_empty() {
            nbt.remove(&key.into());
            return;
        }
        let list = taken
            .iter()
            .map(|g| {
                let r = |p: [i32; 3]| [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]];
                let (a, b) = (r(g.lo), r(g.hi));
                Tag::IntArray(vec![a[0], a[1], a[2], b[0], b[1], b[2]].into())
            })
            .collect();
        nbt.insert(key.into(), Tag::List(list));
        self.save(host);
    }

    /// Puts the areas `take` kept in `nbt` back where the structure landed (`report`).
    pub fn restore(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        nbt: &mut Compound,
        report: &DisassemblyReport,
    ) {
        self.restore_as(host, dimension, nbt, report, KEY);
    }

    /// `restore` from its own key.
    pub fn restore_as(
        &self,
        host: &dyn ServerHost,
        dimension: &str,
        nbt: &mut Compound,
        report: &DisassemblyReport,
        key: &str,
    ) {
        let Some(Tag::List(list)) = nbt.remove(&key.into()) else {
            return;
        };
        let q = mod_api::quarter_turns_quaternion(report.quarter_turns);
        let place = |v: [i32; 3]| {
            let r = mod_api::quaternion_rotate(q, [v[0] as f64, v[1] as f64, v[2] as f64]);
            [
                report.anchor[0] + r[0].round() as i32,
                report.anchor[1] + r[1].round() as i32,
                report.anchor[2] + r[2].round() as i32,
            ]
        };
        let glues: Vec<Glue> = list
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 6 => Some(Glue::new(
                    place([v[0], v[1], v[2]]),
                    place([v[3], v[4], v[5]]),
                )),
                _ => None,
            })
            .collect();
        if glues.is_empty() {
            return;
        }
        self.with(host, |m| {
            m.entry(dimension.to_owned()).or_default().extend(glues)
        });
        self.save(host);
    }

    /// The super glue item used on a block: the first click picks a corner, the second glues the
    /// box between them.
    pub fn click(
        &self,
        host: &mut dyn ServerHost,
        player: u128,
        pos: [i32; 3],
    ) -> Option<InteractionResult> {
        let level = host.players().acting_player()?.level(&*host)?;
        let dim = level.dimension_id().to_owned();
        let first = self.clicks.lock().unwrap().remove(&player);
        match first {
            Some((d, a)) if d == dim && a != pos => {
                if (0..3).all(|i| (a[i] - pos[i]).abs() <= MAX_SPAN) {
                    self.add(&*host, &dim, Glue::new(a, pos));
                    return Some(InteractionResult::Success);
                }
                Some(InteractionResult::Fail)
            }
            _ => {
                self.clicks.lock().unwrap().insert(player, (dim, pos));
                Some(InteractionResult::Success)
            }
        }
    }
}

/// The super glue item.
pub struct GlueItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for GlueItem {
    fn use_on(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let mod_api::HostSide::Server(host) = host else {
            // The client draws the box being chosen from its own clicks.
            super::glue_view::clicked(event.pos);
            return None;
        };
        crate::GLUE.click(host, event.player, event.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glue_files_round_trip_and_join_inside_only() {
        let m = parse("minecraft:overworld 0 0 0 2 1 0\nbad line\n");
        let g = m["minecraft:overworld"][0];
        assert!(g.joins([0, 0, 0], [1, 0, 0]));
        assert!(!g.joins([2, 1, 0], [3, 1, 0]));
    }
}
