//! Moving structure sync: the moving block structures a mod assembled in a level, sent by a
//! Horizon server to the Horizon clients near them, their pose each tick they move, and their
//! removal (docs/modding/src/how-to/world/moving-structures.md).
//!
//! A payload is a varint kind. An addition (0) has a varint count of structures, each: the
//! server's number (long), the level id and the mod's kind (strings), the anchor's origin (three
//! ints), the pivot (three doubles), the pose (position as three doubles, rotation as four
//! doubles), the mod's data (network NBT), then a varint count of blocks, each its local
//! position (three varints) and its state's network id (varint), then a varint count of carried
//! block entities, each its block's index (varint) and its data (network NBT, what clients draw
//! it from). A pose update (1) has a varint
//! count of (number, pose). A removal (2) has a varint count of numbers.
use crate::{
    Error, Result,
    buf::{Reader, Writer},
};
use horizon_core::nbt::Tag;

/// The custom payload channel.
pub const CHANNEL: &str = "horizon:structure_sync";
/// Structures in one message at most: a level's cap.
pub const MAX_STRUCTURES: usize = 256;
/// Blocks in one structure at most.
pub const MAX_BLOCKS: usize = 4096;
/// The longest level id or kind.
const MAX_STRING: usize = 256;

/// Where a structure is: its pivot's place and its turn, a unit quaternion `[x, y, z, w]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseForm {
    pub position: [f64; 3],
    pub rotation: [f64; 4],
}

/// One structure as it travels.
#[derive(Clone, Debug, PartialEq)]
pub struct StructureForm {
    pub id: u64,
    pub level: String,
    pub kind: String,
    pub origin: [i32; 3],
    pub pivot: [f64; 3],
    pub pose: PoseForm,
    pub data: Tag,
    /// Local position and network state id of each block.
    pub blocks: Vec<([i32; 3], u32)>,
    /// The carried block entities' data, by index in `blocks`: what clients draw them from.
    pub block_entities: Vec<(u32, Tag)>,
}

/// A change to what a client holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Structures to hold, replacing any with the same number.
    Add(Vec<StructureForm>),
    /// New poses of held structures.
    Pose(Vec<(u64, PoseForm)>),
    /// Numbers of structures to forget.
    Remove(Vec<u64>),
}

fn check_count(n: usize, max: usize) -> Result<()> {
    if n > max {
        return Err(Error::new(format!("structure sync: {n} entries")));
    }
    Ok(())
}

fn write_pose(w: &mut Writer, p: &PoseForm) {
    p.position.iter().for_each(|&c| w.f64(c));
    p.rotation.iter().for_each(|&c| w.f64(c));
}

fn read_pose(r: &mut Reader) -> Result<PoseForm> {
    Ok(PoseForm {
        position: [r.f64()?, r.f64()?, r.f64()?],
        rotation: [r.f64()?, r.f64()?, r.f64()?, r.f64()?],
    })
}

/// A message's payload; an error for one with more structures or blocks than the caps.
pub fn encode(message: &Message) -> Result<Vec<u8>> {
    let mut w = Writer::new();
    match message {
        Message::Add(forms) => {
            check_count(forms.len(), MAX_STRUCTURES)?;
            w.varint(0);
            w.varint(forms.len() as i32);
            for f in forms {
                check_count(f.blocks.len(), MAX_BLOCKS)?;
                w.i64(f.id as i64);
                w.string(&f.level);
                w.string(&f.kind);
                f.origin.iter().for_each(|&c| w.i32(c));
                f.pivot.iter().for_each(|&c| w.f64(c));
                write_pose(&mut w, &f.pose);
                w.nbt(&f.data);
                w.varint(f.blocks.len() as i32);
                for (pos, state) in &f.blocks {
                    pos.iter().for_each(|&c| w.varint(c));
                    w.varint(*state as i32);
                }
                check_count(f.block_entities.len(), f.blocks.len())?;
                w.varint(f.block_entities.len() as i32);
                for (index, tag) in &f.block_entities {
                    w.varint(*index as i32);
                    w.nbt(tag);
                }
            }
        }
        Message::Pose(poses) => {
            check_count(poses.len(), MAX_STRUCTURES)?;
            w.varint(1);
            w.varint(poses.len() as i32);
            for (id, pose) in poses {
                w.i64(*id as i64);
                write_pose(&mut w, pose);
            }
        }
        Message::Remove(ids) => {
            check_count(ids.len(), MAX_STRUCTURES)?;
            w.varint(2);
            w.varint(ids.len() as i32);
            ids.iter().for_each(|&id| w.i64(id as i64));
        }
    }
    Ok(w.data)
}

/// A payload's message; an error for an unknown kind, more entries than the caps, a cut
/// payload or trailing bytes.
pub fn decode(data: &[u8]) -> Result<Message> {
    let mut r = Reader::new(data);
    let message = match r.varint()? {
        0 => {
            let n = r.count(MAX_STRUCTURES)?;
            let mut forms = Vec::with_capacity(n);
            for _ in 0..n {
                let id = r.i64()? as u64;
                let level = r.string(MAX_STRING)?;
                let kind = r.string(MAX_STRING)?;
                let origin = [r.i32()?, r.i32()?, r.i32()?];
                let pivot = [r.f64()?, r.f64()?, r.f64()?];
                let pose = read_pose(&mut r)?;
                let data = r.nbt()?;
                let count = r.count(MAX_BLOCKS)?;
                let mut blocks = Vec::with_capacity(count);
                for _ in 0..count {
                    let pos = [r.varint()?, r.varint()?, r.varint()?];
                    let state = r.varint()?;
                    if state < 0 {
                        return Err(Error::new("structure sync: negative state"));
                    }
                    blocks.push((pos, state as u32));
                }
                let count = r.count(blocks.len())?;
                let mut block_entities = Vec::with_capacity(count);
                for _ in 0..count {
                    let index = r.varint()?;
                    if index < 0 || index as usize >= blocks.len() {
                        return Err(Error::new("structure sync: block entity index"));
                    }
                    block_entities.push((index as u32, r.nbt()?));
                }
                forms.push(StructureForm {
                    id,
                    level,
                    kind,
                    origin,
                    pivot,
                    pose,
                    data,
                    blocks,
                    block_entities,
                });
            }
            Message::Add(forms)
        }
        1 => {
            let n = r.count(MAX_STRUCTURES)?;
            let mut poses = Vec::with_capacity(n);
            for _ in 0..n {
                let id = r.i64()? as u64;
                poses.push((id, read_pose(&mut r)?));
            }
            Message::Pose(poses)
        }
        2 => {
            let n = r.count(MAX_STRUCTURES)?;
            let mut ids = Vec::with_capacity(n);
            for _ in 0..n {
                ids.push(r.i64()? as u64);
            }
            Message::Remove(ids)
        }
        kind => return Err(Error::new(format!("structure sync: kind {kind}"))),
    };
    if r.remaining() > 0 {
        return Err(Error::new("structure sync: trailing bytes"));
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_round_trips() {
        let pose = PoseForm {
            position: [1.5, 64.5, -2.5],
            rotation: [0.0, 0.6, 0.0, 0.8],
        };
        let add = Message::Add(vec![StructureForm {
            id: 7,
            level: "minecraft:overworld".into(),
            kind: "create:bearing".into(),
            origin: [1, 64, -3],
            pivot: [0.5, 0.5, 0.5],
            pose,
            data: Tag::compound([("angle", Tag::Int(45))]),
            blocks: vec![([0, 0, 0], 1), ([-1, 2, 3], 4000)],
            block_entities: vec![(
                1,
                Tag::compound([("id", Tag::String("minecraft:chest".into()))]),
            )],
        }]);
        for message in [
            add,
            Message::Pose(vec![(7, pose)]),
            Message::Remove(vec![7, 8]),
        ] {
            assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
        }
    }

    #[test]
    fn a_hostile_count_is_refused() {
        let mut w = Writer::new();
        w.varint(2);
        w.varint(MAX_STRUCTURES as i32 + 1);
        assert!(decode(&w.data).is_err());
        assert!(decode(&[9]).is_err());
    }
}
