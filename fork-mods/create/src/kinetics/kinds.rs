//! What each of Create's kinetic blocks is to the network: its rotation axis, the faces it has a
//! shaft on, whether it is a cogwheel, how it splits rotation (gearbox, clutch, gearshift), and
//! its stress impact or capacity (Create's `CStress` defaults, per rpm).
//!
//! Read from a block's name and its state's properties, as Create's `IRotate` implementations
//! answer `getRotationAxis` and `hasShaftTowards`.

use super::geometry::{Axis, Dir};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cog {
    None,
    Small,
    Large,
}

/// How a block's sides relate to each other: Create's `DirectionalShaftHalvesBlockEntity`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    None,
    /// `GearboxBlockEntity`: the faces off the source's axis turn by the source's axis direction.
    Gearbox,
    /// `ClutchBlockEntity`: powered, the far half is let go.
    Clutch {
        powered: bool,
    },
    /// `GearshiftBlockEntity`: powered, the far half turns the other way.
    Gearshift {
        powered: bool,
    },
    /// `SequencedGearshiftBlockEntity.getRotationSpeedModifier`: the faces off the source turn
    /// by the running instruction's speed modifier (0 while idle: the far side stops).
    Sequenced {
        modifier: i8,
    },
}

/// What makes a generator turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Generator {
    None,
    /// `HandCrankBlockEntity`: 32 rpm towards its facing while used.
    Crank {
        facing: Dir,
        rpm: f32,
    },
    /// `WaterWheelBlockEntity`: 8 rpm / size by the water flowing past.
    WaterWheel {
        size: u8,
    },
    /// `CreativeMotorBlockEntity`: its set speed towards its facing.
    Motor {
        facing: Dir,
    },
    /// `WindmillBearingBlockEntity`: 1 rpm per 8 sails (1 to 16) while assembled.
    Windmill,
    Steam,
}

/// Which renderer draws the block's turning parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// `DrillRenderer`: the head turns about the facing.
    Drill,
    /// The block's own model turns (shafts, cogwheels: drawn by their block entity only).
    Whole,
    /// A shaft half turns on each face with a shaft; the casing stays (gearboxes, encased shafts).
    ShaftHalves,
    /// The crank's handle turns on the block's base.
    Crank,
    /// The wheel turns: the block's own model.
    Wheel,
    /// A shaft half on its shaft face; the body stays (motors, machines).
    ShaftFacing,
    /// The press: its shaft turns, its head goes down and up (`MechanicalPressRenderer`).
    Press,
    /// The millstone: its inner stone turns.
    Millstone,
    /// The mixer: its cog turns, its whisk dips into the basin and spins.
    Mixer,
    /// The fan: its propeller turns.
    Fan,
    /// A belt part, with a pulley at its ends.
    Belt,
    /// `BearingRenderer`: the top turns with the bearing's angle, the shaft behind it with the
    /// network (mechanical and windmill bearings).
    Bearing,
    /// `BearingRenderer` on a clockwork bearing: the top turns with the hour hand.
    Clockwork,
    /// `GantryCarriageRenderer`: a shaft across it turns, its cogs turn at half the speed.
    Gantry,
    /// A mechanical piston: its shaft turns; poles and head are drawn while it moves.
    Piston,
    /// A rope pulley: its shaft turns; rope and magnet are drawn while it moves.
    Pulley,
    HosePulley,
    /// `EncasedCogRenderer`: the cog (no shaft) turns inside the casing, with shaft halves on
    /// the faces that have a shaft.
    EncasedCog,
    /// `PumpRenderer`: the pump's cog turns about its facing.
    Pump,
    /// `ArmRenderer`: the cog turns; base, arms, head and claw follow the arm's target.
    Arm,
    /// `DeployerRenderer`: the shaft turns; the pole and hand move with the deployer's state.
    Deployer,
    /// Nothing turns where it can be seen.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desc {
    pub axis: Axis,
    /// Bit `Dir::bit` per face with a shaft.
    pub shafts: u8,
    pub cog: Cog,
    pub split: Split,
    pub generator: Generator,
    /// Stress units per rpm this block takes (`BlockStressValues.getImpact`).
    pub impact: f32,
    /// Stress units per rpm this generator gives (`BlockStressValues.getCapacity`).
    pub capacity: f32,
    pub look: Look,
    /// A belt part's step to the next part (`nextSegmentPosition`): its parts turn together.
    pub belt: Option<[i32; 3]>,
    /// A chain drive's chain (`ChainDriveBlock`).
    pub chain: Option<Chain>,
    /// A gantry shaft (its facing, powered) or a carriage (its facing): a powered shaft passes
    /// rotation through the carriage's pinion (`propagateRotationTo`).
    pub gantry: Option<Gantry>,
    /// A rotation speed controller (`SpeedControllerBlock`): it drives a large cogwheel above it
    /// at its set speed instead of by a ratio (`RotationPropagator.isLargeCogToSpeedController`).
    pub controller: bool,
    /// A chain conveyor: its chains reach other chain conveyors far off (`Node::links`, read from
    /// its block entity's `Connections`), which turn with it 1:1
    /// (`ChainConveyorBlockEntity.addPropagationLocations` / `propagateRotationTo`).
    pub links: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gantry {
    Shaft { facing: Dir, powered: bool },
    Carriage { facing: Dir },
}

/// `GantryCarriageBlockEntity.getGantryPinionModifier`.
pub fn pinion_modifier(shaft: Dir, pinion: Dir) -> f32 {
    let step = shaft.normal().iter().sum::<i32>() as f32;
    let flip = match shaft.axis() {
        Axis::Y => matches!(pinion, Dir::North | Dir::East),
        Axis::X => matches!(pinion, Dir::Down | Dir::South),
        Axis::Z => matches!(pinion, Dir::Up | Dir::West),
    };
    if flip { -step } else { step }
}

/// The chain of an encased chain drive or adjustable chain gearshift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chain {
    pub state: super::chain_drive::ChainState,
    /// `ChainDriveBlock.getRotationSpeedModifier`'s factor for this block: 1, or an adjustable
    /// gearshift's by its signal (set from its block entity by the network).
    pub modifier: f32,
    pub adjustable: bool,
}

impl Desc {
    /// A plain block on `axis` with shafts on the faces in `shafts` (`Dir::bit`s): no cog, no
    /// split, no generator, no stress, drawn as shaft halves.
    pub fn new(axis: Axis, shafts: u8) -> Desc {
        Desc {
            axis,
            shafts,
            cog: Cog::None,
            split: Split::None,
            generator: Generator::None,
            impact: 0.0,
            capacity: 0.0,
            look: Look::ShaftHalves,
            belt: None,
            chain: None,
            gantry: None,
            controller: false,
            links: false,
        }
    }

    pub fn has_shaft(&self, d: Dir) -> bool {
        self.shafts & d.bit() != 0
    }

    pub fn is_small_cog(&self) -> bool {
        self.cog == Cog::Small
    }

    pub fn is_large_cog(&self) -> bool {
        self.cog == Cog::Large
    }

    pub fn is_generator(&self) -> bool {
        self.generator != Generator::None
    }
}

/// Both faces of `axis`, as `Desc::shafts` bits.
pub fn both(axis: Axis) -> u8 {
    Dir::of(axis, true).bit() | Dir::of(axis, false).bit()
}

/// The blocks the kinetic network knows, by path in Create's namespace.
pub const KINETIC_BLOCKS: &[&str] = &[
    "shaft",
    "powered_shaft",
    "cogwheel",
    "large_cogwheel",
    "andesite_encased_shaft",
    "brass_encased_shaft",
    "andesite_encased_cogwheel",
    "brass_encased_cogwheel",
    "andesite_encased_large_cogwheel",
    "brass_encased_large_cogwheel",
    "gearbox",
    "encased_chain_drive",
    "adjustable_chain_gearshift",
    "clutch",
    "gearshift",
    "hand_crank",
    "water_wheel",
    "large_water_wheel",
    "creative_motor",
    "mechanical_press",
    "mechanical_mixer",
    "millstone",
    "encased_fan",
    "turntable",
    "crushing_wheel",
    "speedometer",
    "stressometer",
    "belt",
    "mechanical_pump",
    "mechanical_saw",
    "mechanical_drill",
    "gantry_shaft",
    "gantry_carriage",
    "copper_valve_handle",
    "white_valve_handle",
    "orange_valve_handle",
    "magenta_valve_handle",
    "light_blue_valve_handle",
    "yellow_valve_handle",
    "lime_valve_handle",
    "pink_valve_handle",
    "gray_valve_handle",
    "light_gray_valve_handle",
    "cyan_valve_handle",
    "purple_valve_handle",
    "blue_valve_handle",
    "brown_valve_handle",
    "green_valve_handle",
    "red_valve_handle",
    "black_valve_handle",
    "mechanical_bearing",
    "windmill_bearing",
    "clockwork_bearing",
    "mechanical_piston",
    "sticky_mechanical_piston",
    "rope_pulley",
    "hose_pulley",
    "mechanical_arm",
    "deployer",
    "fluid_valve",
    "mechanical_crafter",
    "rotation_speed_controller",
];

/// `KINETIC_BLOCKS` and every feature's kinetic blocks (`features::KineticBlock`).
pub fn all_kinetic_blocks() -> &'static [&'static str] {
    static ALL: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = KINETIC_BLOCKS.to_vec();
        for k in crate::features::kinetic_blocks() {
            if !all.contains(&k.path) {
                all.push(k.path);
            }
        }
        all
    })
}

/// What `block` (Create's path) in the state `prop` reads is to the network; None for a block the
/// network doesn't know.
pub fn describe(block: &str, prop: &dyn Fn(&str) -> Option<String>) -> Option<Desc> {
    let axis = || prop("axis").and_then(|a| Axis::parse(&a));
    let facing = || prop("facing").and_then(|f| Dir::parse(&f));
    let flag = |name: &str| prop(name).as_deref() == Some("true");
    let d = match block {
        "shaft" | "powered_shaft" => {
            let a = axis()?;
            Desc {
                generator: if block == "powered_shaft" { Generator::Steam } else { Generator::None },
                look: Look::Whole,
                ..Desc::new(a, both(a))
            }
        }
        "andesite_encased_shaft" | "brass_encased_shaft" => {
            let a = axis()?;
            Desc::new(a, both(a))
        }
        "cogwheel" | "large_cogwheel" => {
            let a = axis()?;
            Desc {
                cog: if block == "cogwheel" {
                    Cog::Small
                } else {
                    Cog::Large
                },
                look: Look::Whole,
                ..Desc::new(a, both(a))
            }
        }
        "andesite_encased_cogwheel"
        | "brass_encased_cogwheel"
        | "andesite_encased_large_cogwheel"
        | "brass_encased_large_cogwheel" => {
            let a = axis()?;
            let mut shafts = 0;
            if flag("top_shaft") {
                shafts |= Dir::of(a, true).bit();
            }
            if flag("bottom_shaft") {
                shafts |= Dir::of(a, false).bit();
            }
            Desc {
                cog: if block.contains("large") {
                    Cog::Large
                } else {
                    Cog::Small
                },
                look: Look::EncasedCog,
                ..Desc::new(a, shafts)
            }
        }
        "encased_chain_drive" | "adjustable_chain_gearshift" => {
            let a = axis()?;
            let adjustable = block == "adjustable_chain_gearshift";
            Desc {
                chain: Some(Chain {
                    state: super::chain_drive::ChainState {
                        axis: a,
                        along_first: flag("axis_along_first"),
                        part: super::chain_drive::Part::parse(&prop("part")?)?,
                    },
                    modifier: if adjustable && flag("powered") { 2.0 } else { 1.0 },
                    adjustable,
                }),
                ..Desc::new(a, both(a))
            }
        }
        "gearbox" => {
            let a = axis()?;
            let shafts = Dir::ALL
                .iter()
                .filter(|d| d.axis() != a)
                .fold(0, |m, d| m | d.bit());
            Desc {
                split: Split::Gearbox,
                ..Desc::new(a, shafts)
            }
        }
        "clutch" | "gearshift" => {
            let a = axis()?;
            let powered = flag("powered");
            Desc {
                split: if block == "clutch" {
                    Split::Clutch { powered }
                } else {
                    Split::Gearshift { powered }
                },
                ..Desc::new(a, both(a))
            }
        }
        "hand_crank" => {
            let f = facing()?;
            Desc {
                generator: Generator::Crank {
                    facing: f,
                    rpm: 32.0,
                },
                capacity: 8.0,
                look: Look::Crank,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        // `ValveHandleBlock`: a hand crank (32 rpm, 8 su per rpm) turned a set angle per use,
        // whose whole block turns (`getRenderedHandle`).
        p if p.ends_with("valve_handle") => {
            let f = facing()?;
            Desc {
                generator: Generator::Crank {
                    facing: f,
                    rpm: 32.0,
                },
                capacity: 8.0,
                look: Look::Whole,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        "water_wheel" | "large_water_wheel" => {
            let a = axis().or_else(|| facing().map(Dir::axis))?;
            let large = block == "large_water_wheel";
            Desc {
                generator: Generator::WaterWheel {
                    size: if large { 2 } else { 1 },
                },
                capacity: if large { 128.0 } else { 32.0 },
                look: Look::Wheel,
                ..Desc::new(a, both(a))
            }
        }
        // `SawBlock` (`DirectionalAxisKineticBlock`): the axis off its facing that
        // `axis_along_first` picks, a shaft both ways, 4 su per rpm.
        // `SawBlock.getRotationAxis`: a sideways saw turns about its facing.
        // `SawBlock.hasShaftTowards`: its shaft only behind it.
        "mechanical_saw" if facing()?.axis() != Axis::Y => {
            let f = facing()?;
            Desc {
                impact: 4.0,
                look: Look::None,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        "mechanical_saw" | "deployer" => {
            let f = facing()?;
            let first = flag("axis_along_first");
            let a = match f.axis() {
                Axis::X => {
                    if first {
                        Axis::Y
                    } else {
                        Axis::Z
                    }
                }
                Axis::Y => {
                    if first {
                        Axis::X
                    } else {
                        Axis::Z
                    }
                }
                Axis::Z => {
                    if first {
                        Axis::X
                    } else {
                        Axis::Y
                    }
                }
            };
            Desc {
                impact: 4.0,
                look: if block == "deployer" {
                    Look::Deployer
                } else {
                    Look::None
                },
                ..Desc::new(a, both(a))
            }
        }
        // `GantryShaftBlock`: a shaft along its facing, the whole model turning.
        "gantry_shaft" => {
            let f = facing()?;
            let a = f.axis();
            Desc {
                look: Look::Whole,
                gantry: Some(Gantry::Shaft {
                    facing: f,
                    powered: flag("powered"),
                }),
                ..Desc::new(a, both(a))
            }
        }
        // `GantryCarriageBlock` (`DirectionalAxisKineticBlock`): a shaft across its facing.
        "gantry_carriage" => {
            let a = gauge_axis(facing()?, flag("axis_along_first"));
            Desc {
                look: Look::Gantry,
                gantry: Some(Gantry::Carriage { facing: facing()? }),
                ..Desc::new(a, both(a))
            }
        }
        // `DrillBlock` (`DirectionalKineticBlock`): turns about its facing, a shaft at its back,
        // 4 su per rpm.
        "mechanical_drill" => {
            let f = facing()?;
            Desc {
                impact: 4.0,
                look: Look::Drill,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        // `PumpBlock`: a small cogwheel on its facing's axis with no shaft (`ICogWheel`),
        // 4 su per rpm.
        "mechanical_pump" => {
            let f = facing()?;
            Desc {
                cog: Cog::Small,
                impact: 4.0,
                look: Look::Pump,
                ..Desc::new(f.axis(), 0)
            }
        }
        "creative_motor" => {
            let f = facing()?;
            Desc {
                generator: Generator::Motor { facing: f },
                capacity: 16384.0,
                look: Look::ShaftFacing,
                ..Desc::new(f.axis(), f.bit())
            }
        }
        // Machines (slice 3 gives them their work; here they take their stress).
        "mechanical_press" => {
            // `MechanicalPressBlock`: its shaft runs along its horizontal facing's axis.
            let a = facing().unwrap_or(Dir::North).axis();
            Desc {
                impact: 8.0,
                look: Look::Press,
                ..Desc::new(a, both(a))
            }
        }
        // `ArmBlock`: a small cogwheel about y, 2 su per rpm.
        "mechanical_arm" => Desc {
            cog: Cog::Small,
            impact: 2.0,
            look: Look::Arm,
            ..Desc::new(Axis::Y, 0)
        },
        "mechanical_mixer" => Desc {
            cog: Cog::Small,
            impact: 4.0,
            look: Look::Mixer,
            ..Desc::new(Axis::Y, 0)
        },
        "millstone" => Desc {
            cog: Cog::Small,
            impact: 4.0,
            look: Look::Millstone,
            ..Desc::new(Axis::Y, Dir::Down.bit())
        },
        "encased_fan" => {
            let f = facing()?;
            Desc {
                impact: 2.0,
                look: Look::Fan,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        "turntable" => Desc {
            impact: 4.0,
            look: Look::Whole,
            ..Desc::new(Axis::Y, Dir::Down.bit())
        },
        "crushing_wheel" => {
            let a = axis()?;
            Desc {
                impact: 8.0,
                look: Look::Whole,
                ..Desc::new(a, both(a))
            }
        }
        "belt" => {
            // `BeltBlock`: the pulleys at its ends turn across its facing.
            let f = facing()?;
            let slope = crate::logistics::belt::Slope::parse(&prop("slope").unwrap_or_default());
            let a = if slope == crate::logistics::belt::Slope::Sideways {
                Axis::Y
            } else if f.axis() == Axis::X {
                Axis::Z
            } else {
                Axis::X
            };
            let pulley = prop("part").is_some_and(|p| p != "middle");
            let chain = if slope == crate::logistics::belt::Slope::Sideways {
                crate::logistics::belt::step(f, crate::logistics::belt::Slope::Horizontal)
            } else {
                crate::logistics::belt::step(f, slope)
            };
            Desc {
                look: Look::Belt,
                belt: Some(chain),
                ..Desc::new(a, if pulley { both(a) } else { 0 })
            }
        }
        "mechanical_bearing" => {
            // `BearingBlock`: its shaft is behind it.
            let f = facing()?;
            Desc {
                impact: 4.0,
                look: Look::Bearing,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        "clockwork_bearing" => {
            let f = facing()?;
            Desc {
                impact: 4.0,
                look: Look::Clockwork,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        "windmill_bearing" => {
            let f = facing()?;
            Desc {
                generator: Generator::Windmill,
                capacity: 512.0,
                look: Look::Bearing,
                ..Desc::new(f.axis(), f.opposite().bit())
            }
        }
        "mechanical_piston" | "sticky_mechanical_piston" => {
            // `MechanicalPistonBlock` (`DirectionalAxisKineticBlock`): a shaft across its facing.
            let f = facing()?;
            let a = gauge_axis(f, flag("axis_along_first"));
            Desc {
                impact: 4.0,
                look: Look::Piston,
                ..Desc::new(a, both(a))
            }
        }
        "rope_pulley" => {
            // `PulleyBlock`: a shaft along its horizontal axis.
            let a = axis()?;
            Desc {
                impact: 4.0,
                look: Look::Pulley,
                ..Desc::new(a, both(a))
            }
        }
        "hose_pulley" => {
            let shaft = crate::fluids::hose::clock(facing()?);
            Desc {
                impact: 4.0,
                look: Look::HosePulley,
                ..Desc::new(shaft.axis(), shaft.bit())
            }
        }
        "mechanical_crafter" => {
            // `MechanicalCrafterBlock` (`HorizontalKineticBlock`, `ICogWheel`): a small cog
            // about its facing and no shaft (driven by cogs beside it), 2 su/rpm.
            let f = facing()?;
            Desc {
                cog: Cog::Small,
                impact: 2.0,
                look: Look::EncasedCog,
                ..Desc::new(f.axis(), 0)
            }
        }
        "fluid_valve" => {
            // `FluidValveBlock` (`DirectionalAxisKineticBlock`, no stress): a shaft across its
            // facing; the pipe runs along the third axis.
            let f = facing()?;
            let a = gauge_axis(f, flag("axis_along_first"));
            Desc {
                look: Look::ShaftHalves,
                ..Desc::new(a, both(a))
            }
        }
        // `SpeedControllerBlock` (`HorizontalAxisKineticBlock`): a shaft along its horizontal
        // axis, no stress of its own; its renderer turns the shaft through it.
        "rotation_speed_controller" => {
            let a = axis()?;
            Desc {
                controller: true,
                look: Look::ShaftHalves,
                ..Desc::new(a, both(a))
            }
        }
        "speedometer" | "stressometer" => {
            // `GaugeBlock`: the shaft runs across the face it shows, by `axis_along_first`.
            let f = facing()?;
            let along_first = flag("axis_along_first");
            let a = gauge_axis(f, along_first);
            Desc {
                look: Look::None,
                ..Desc::new(a, both(a))
            }
        }
        // A feature's kinetic block (`features::KineticBlock`).
        _ => return crate::features::kinetic_block(block).and_then(|k| (k.describe)(prop)),
    };
    Some(d)
}

/// `DirectionalAxisKineticBlock.getRotationAxis`: the axis across `facing` that
/// `axis_along_first` picks.
pub fn gauge_axis(facing: Dir, along_first: bool) -> Axis {
    match (facing.axis(), along_first) {
        (Axis::X, true) => Axis::Y,
        (Axis::X, false) => Axis::Z,
        (Axis::Y, true) => Axis::X,
        (Axis::Y, false) => Axis::Z,
        (Axis::Z, true) => Axis::X,
        (Axis::Z, false) => Axis::Y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn a_gearbox_has_shafts_off_its_axis_only() {
        let d = describe("gearbox", &props(&[("axis", "y")])).unwrap();
        assert!(!d.has_shaft(Dir::Up) && !d.has_shaft(Dir::Down));
        assert!(
            Dir::ALL
                .iter()
                .filter(|d| d.axis() != Axis::Y)
                .all(|f| d.has_shaft(*f))
        );
    }

    #[test]
    fn a_crank_has_its_shaft_behind_it() {
        let d = describe("hand_crank", &props(&[("facing", "up")])).unwrap();
        assert!(d.has_shaft(Dir::Down) && !d.has_shaft(Dir::Up));
    }
}
