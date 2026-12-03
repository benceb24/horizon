//! Encased chain drives and adjustable chain gearshifts (`ChainDriveBlock`,
//! `ChainGearshiftBlock`): a pillar with a shaft both ways along `axis` whose casing chains it to
//! the drives beside it along one connection axis. `part` says which way a drive connects
//! (`start` towards the positive side, `end` the negative, `middle` both, `none` neither);
//! `axis_along_first` picks the connection axis among the two off `axis`.

use super::geometry::{Axis, Dir};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Start,
    Middle,
    End,
    None,
}

impl Part {
    pub fn parse(s: &str) -> Option<Part> {
        Some(match s {
            "start" => Part::Start,
            "middle" => Part::Middle,
            "end" => Part::End,
            "none" => Part::None,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Part::Start => "start",
            Part::Middle => "middle",
            Part::End => "end",
            Part::None => "none",
        }
    }
}

/// What a chain drive's state says about its chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainState {
    pub axis: Axis,
    pub along_first: bool,
    pub part: Part,
}

/// `getConnectionAxis`.
pub fn connection_axis(axis: Axis, along_first: bool) -> Axis {
    if along_first {
        if axis == Axis::X { Axis::Y } else { Axis::X }
    } else if axis == Axis::Z {
        Axis::Y
    } else {
        Axis::Z
    }
}

/// `facingAlongFirst`: whether a face's axis is the first of the two off `axis`.
fn along_first_of(axis: Axis, face_axis: Axis) -> bool {
    if axis == Axis::X {
        face_axis == Axis::Y
    } else {
        face_axis == Axis::X
    }
}

impl ChainState {
    pub fn connection(&self) -> Axis {
        connection_axis(self.axis, self.along_first)
    }

    /// `ChainDriveBlock.updateShape(state, face, neighbour)`: `neighbour` is the chain drive on
    /// that face, if it is one.
    pub fn update_shape(self, face: Dir, neighbour: Option<ChainState>) -> ChainState {
        let mut part = self.part;
        let mut along_first = self.along_first;
        let connection = self.connection();
        let face_axis = face.axis();
        let facing_along_first = along_first_of(self.axis, face_axis);
        let positive = face.positive();
        if self.axis == face_axis {
            return self;
        }
        let Some(other) = neighbour else {
            if facing_along_first != along_first || part == Part::None {
                return self;
            }
            if part == Part::Middle {
                part = if positive { Part::End } else { Part::Start };
                return ChainState { part, ..self };
            }
            if (part == Part::Start) == positive {
                return ChainState {
                    part: Part::None,
                    ..self
                };
            }
            return self;
        };
        if other.axis == face_axis {
            return self;
        }
        if other.part != Part::None && other.connection() != face_axis {
            return self;
        }
        if part == Part::None {
            part = if positive { Part::Start } else { Part::End };
            along_first = facing_along_first;
        } else if connection != face_axis {
            return self;
        }
        if (part == Part::Start) != positive {
            part = Part::Middle;
        }
        ChainState {
            part,
            along_first,
            ..self
        }
    }

    /// Whether the chain reaches out of this drive towards `facing` (`areBlocksConnected`'s
    /// part test).
    pub fn reaches(&self, facing: Dir) -> bool {
        facing.axis() == self.connection()
            && if facing.positive() {
                matches!(self.part, Part::Middle | Part::Start)
            } else {
                matches!(self.part, Part::Middle | Part::End)
            }
    }
}

/// `ChainGearshiftBlockEntity.getModifierForSignal`.
pub fn gearshift_modifier(signal: i32) -> f32 {
    if signal == 0 {
        1.0
    } else {
        1.0 + (signal + 1) as f32 / 16.0
    }
}

pub fn is_chain_drive(path: &str) -> bool {
    matches!(path, "encased_chain_drive" | "adjustable_chain_gearshift")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(axis: Axis) -> ChainState {
        ChainState {
            axis,
            along_first: true,
            part: Part::None,
        }
    }

    #[test]
    fn two_drives_side_by_side_chain_to_each_other() {
        // Vertical shafts, the second drive east of the first.
        let a = single(Axis::Y).update_shape(Dir::East, Some(single(Axis::Y)));
        assert_eq!(a.part, Part::Start);
        assert_eq!(a.connection(), Axis::X);
        let b = single(Axis::Y).update_shape(Dir::West, Some(a));
        assert_eq!(b.part, Part::End);
        assert!(a.reaches(Dir::East) && b.reaches(Dir::West) && !a.reaches(Dir::West));
    }

    #[test]
    fn a_drive_between_two_becomes_the_middle_and_losing_one_ends_the_chain() {
        let start = single(Axis::Y).update_shape(Dir::East, Some(single(Axis::Y)));
        let mid = start.update_shape(Dir::West, Some(start));
        assert_eq!(mid.part, Part::Middle);
        assert_eq!(mid.update_shape(Dir::East, None).part, Part::End);
        assert_eq!(start.update_shape(Dir::East, None).part, Part::None);
    }

    #[test]
    fn a_drive_stacked_on_a_vertical_line_does_not_chain_along_its_shaft() {
        let a = single(Axis::Y).update_shape(Dir::Up, Some(single(Axis::Y)));
        assert_eq!(a.part, Part::None);
    }

    #[test]
    fn the_adjustable_gearshift_speeds_up_with_signal() {
        assert_eq!(gearshift_modifier(0), 1.0);
        assert_eq!(gearshift_modifier(15), 2.0);
    }
}
