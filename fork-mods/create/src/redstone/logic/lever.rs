//! The analog lever (`AnalogLeverBlock`, `AnalogLeverBlockEntity`, `AnalogLeverRenderer`): each
//! click raises its signal by one (sneaking: lowers it), 0 to 15. The signal changes at once; the
//! blocks around it hear it 15 ticks after the last click (`lastChange`).

use mod_api::{Compound, LevelHost, Tag};

use crate::kinetics::geometry::Dir;
use crate::kinetics::world as kw;

pub const STATE: &str = "State";
pub const CHANGE_TIMER: &str = "ChangeTimer";

/// `FaceAttachedHorizontalDirectionalBlock.getConnectedDirection`: towards the block it hangs on,
/// reversed (up on a floor).
pub fn connected(face: &str, facing: Dir) -> Dir {
    match face {
        "ceiling" => Dir::Down,
        "floor" => Dir::Up,
        _ => facing,
    }
}

pub fn connected_of(level: &dyn LevelHost, state: mod_api::BlockState) -> Dir {
    let facing = crate::redstone::state::lprop(level, state, "facing").as_deref().and_then(Dir::parse).unwrap_or(Dir::North);
    connected(crate::redstone::state::lprop(level, state, "face").as_deref().unwrap_or("floor"), facing)
}

/// `changeState`: the new `State` and `ChangeTimer`, or None when it stays.
pub fn change(nbt: &Compound, back: bool) -> Option<Compound> {
    let prev = kw::get_i32(nbt, STATE);
    let state = (prev + if back { -1 } else { 1 }).clamp(0, 15);
    if state == prev {
        return None;
    }
    let mut write = Compound::new();
    write.insert(STATE.into(), Tag::Int(state));
    write.insert(CHANGE_TIMER.into(), Tag::Int(15));
    Some(write)
}

/// `useWithoutItem`'s click pitch: `0.25 + (state + 5) / 15 * 0.5`.
pub fn pitch(state: i32) -> f32 {
    0.25 + (state + 5) as f32 / 15.0 * 0.5
}

/// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement` (its first choice): on a floor or
/// ceiling facing the way the player looks, on a wall facing away from it.
pub fn placement(looking: Dir, horizontal: Dir) -> (&'static str, Dir) {
    match looking {
        Dir::Up => ("ceiling", horizontal),
        Dir::Down => ("floor", horizontal),
        d => ("wall", d.opposite()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_count_from_0_to_15() {
        let mut nbt = Compound::new();
        for _ in 0..20 {
            if let Some(w) = change(&nbt, false) {
                nbt.insert(STATE.into(), w.get(&STATE.into()).unwrap().clone());
            }
        }
        assert_eq!(kw::get_i32(&nbt, STATE), 15);
        assert!(change(&nbt, false).is_none());
        let w = change(&nbt, true).unwrap();
        assert_eq!(kw::get_i32(&w, STATE), 14);
        assert_eq!(kw::get_i32(&w, CHANGE_TIMER), 15);
    }

    #[test]
    fn strong_power_goes_into_the_block_it_hangs_on() {
        assert_eq!(connected("floor", Dir::East), Dir::Up);
        assert_eq!(connected("ceiling", Dir::East), Dir::Down);
        // On a west wall (hanging on the block to its west) it faces east.
        assert_eq!(connected("wall", Dir::East), Dir::East);
        assert_eq!(placement(Dir::West, Dir::West), ("wall", Dir::East));
    }
}
