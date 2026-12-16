//! Potato cannon projectiles in flight, kept with the world (`PotatoProjectileEntity`'s saved
//! data: `Item`, `Motion`, `Pos`, owner and the stuck entity).
//!
//! Create's projectile is an entity, saved with its chunk. Here a projectile is the mod's own
//! simulation shown by an unsaved `item_display`, so the ones in flight are written to the
//! world's `potato_projectiles.dat` (a [`Saved`]) each tick while any fly, and started again when
//! the world is opened: each one as soon as its block's chunk is loaded (those whose chunk never
//! loads stay in the file, as an entity stays in its unloaded chunk).

use mod_api::{Compound, Tag};

use crate::saved::{Saved, SavedData};

/// One saved projectile.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub dimension: String,
    pub pos: [f64; 3],
    pub motion: [f64; 3],
    /// The projectile type's name (`ProjectileType::name`).
    pub kind: String,
    /// The ammo stack, as `ItemStack::to_nbt` writes it.
    pub item: Compound,
    pub owner: Option<u128>,
    pub left_owner: bool,
    pub age: i32,
    pub recovery: f64,
    /// The stuck entity's UUID, offset and fall speed.
    pub stuck: Option<(u128, [f64; 3], f64)>,
    pub random: u32,
}

/// The file's content, and whether this world's shots were started again yet (not saved: a
/// world opened again reads the file fresh).
#[derive(Default)]
pub struct Shots {
    pub shots: Vec<Shot>,
    pub restored: bool,
}

pub static SHOTS: Saved<Shots> = Saved::new();

fn put_uuid(c: &mut Compound, key: &str, uuid: u128) {
    c.insert(format!("{key}Most").as_str().into(), Tag::Long((uuid >> 64) as u64 as i64));
    c.insert(format!("{key}Least").as_str().into(), Tag::Long(uuid as u64 as i64));
}

fn get_uuid(c: &Compound, key: &str) -> Option<u128> {
    let hi = c.get(&format!("{key}Most").as_str().into());
    let lo = c.get(&format!("{key}Least").as_str().into());
    match (hi, lo) {
        (Some(Tag::Long(hi)), Some(Tag::Long(lo))) => Some(((*hi as u64 as u128) << 64) | (*lo as u64 as u128)),
        _ => None,
    }
}

fn put_vec(c: &mut Compound, key: &str, v: [f64; 3]) {
    c.insert(key.into(), Tag::List(v.iter().map(|x| Tag::Double(x.to_bits())).collect::<Vec<_>>().into()));
}

fn get_vec(c: &Compound, key: &str) -> Option<[f64; 3]> {
    let Some(Tag::List(l)) = c.get(&key.into()) else { return None };
    let v: Vec<f64> = l
        .iter()
        .filter_map(|t| match t {
            Tag::Double(b) => Some(f64::from_bits(*b)),
            _ => None,
        })
        .collect();
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

fn get_double(c: &Compound, key: &str) -> f64 {
    match c.get(&key.into()) {
        Some(Tag::Double(b)) => f64::from_bits(*b),
        _ => 0.0,
    }
}

fn get_int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(i)) => *i,
        Some(Tag::Byte(b)) => i32::from(*b),
        _ => 0,
    }
}

fn get_string(c: &Compound, key: &str) -> Option<String> {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

impl Shot {
    fn save(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("Dim".into(), Tag::String(self.dimension.as_str().into()));
        put_vec(&mut c, "Pos", self.pos);
        put_vec(&mut c, "Motion", self.motion);
        c.insert("Type".into(), Tag::String(self.kind.as_str().into()));
        c.insert("Item".into(), Tag::Compound(self.item.clone()));
        if let Some(owner) = self.owner {
            put_uuid(&mut c, "Owner", owner);
        }
        c.insert("LeftOwner".into(), Tag::Byte(i8::from(self.left_owner)));
        c.insert("Age".into(), Tag::Int(self.age));
        c.insert("Recovery".into(), Tag::Double(self.recovery.to_bits()));
        if let Some((uuid, offset, fall)) = self.stuck {
            put_uuid(&mut c, "Stuck", uuid);
            put_vec(&mut c, "StuckOffset", offset);
            c.insert("StuckFallSpeed".into(), Tag::Double(fall.to_bits()));
        }
        c.insert("Random".into(), Tag::Int(self.random as i32));
        c
    }

    fn load(c: &Compound) -> Option<Shot> {
        let item = match c.get(&"Item".into()) {
            Some(Tag::Compound(i)) => i.clone(),
            _ => return None,
        };
        let stuck = get_uuid(c, "Stuck").map(|u| (u, get_vec(c, "StuckOffset").unwrap_or([0.0; 3]), get_double(c, "StuckFallSpeed")));
        Some(Shot {
            dimension: get_string(c, "Dim")?,
            pos: get_vec(c, "Pos")?,
            motion: get_vec(c, "Motion")?,
            kind: get_string(c, "Type")?,
            item,
            owner: get_uuid(c, "Owner"),
            left_owner: get_int(c, "LeftOwner") != 0,
            age: get_int(c, "Age"),
            recovery: get_double(c, "Recovery"),
            stuck,
            random: get_int(c, "Random") as u32,
        })
    }
}

impl SavedData for Shots {
    const FILE: &'static str = "potato_projectiles.dat";

    fn load(nbt: &Compound) -> Self {
        let mut shots = Vec::new();
        if let Some(Tag::List(l)) = nbt.get(&"Projectiles".into()) {
            for t in l.iter() {
                if let Tag::Compound(c) = t
                    && let Some(shot) = Shot::load(c)
                {
                    shots.push(shot);
                }
            }
        }
        Shots { shots, restored: false }
    }

    fn save(&self) -> Compound {
        let list: Vec<Tag> = self.shots.iter().map(|s| Tag::Compound(s.save())).collect();
        let mut nbt = Compound::new();
        nbt.insert("Projectiles".into(), Tag::List(list.into()));
        nbt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_reads_back_as_written() {
        let mut item = Compound::new();
        item.insert("id".into(), Tag::String("minecraft:potato".into()));
        let shot = Shot {
            dimension: "minecraft:overworld".into(),
            pos: [1.5, 120.25, -3.0],
            motion: [0.1, -0.2, 2.5],
            kind: "potato".into(),
            item,
            owner: Some(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
            left_owner: true,
            age: 17,
            recovery: 0.25,
            stuck: Some((42, [0.1, 0.5, -0.2], 0.014)),
            random: 123_456,
        };
        let file = Shots { shots: vec![shot.clone()], restored: true };
        let back = Shots::load(&file.save());
        assert_eq!(back.shots, vec![shot]);
        assert!(!back.restored);
    }
}
