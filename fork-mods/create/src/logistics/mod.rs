//! Moving items: belts.
pub mod belt;
pub mod chute;
pub mod funnel;
pub mod funnel_flap;
pub mod inventory;
pub mod tunnel;
pub mod vault;
pub mod arm;
pub mod filter;
pub mod arm_item;
pub mod deployer;
pub mod filter_screen;
pub mod value_box;
pub mod value_hover;
pub mod value_settings;
pub mod more;

/// Arms and deployers whose neighbours changed, by dimension: they read their redstone signal on
/// their next tick (`redstoneUpdate` from `neighborChanged`; Create doesn't read it when they
/// are placed by a command, as the block entity isn't there yet).
static REDSTONE: std::sync::Mutex<Vec<(String, [i32; 3])>> = std::sync::Mutex::new(Vec::new());

pub fn redstone_changed(dimension: &str, pos: [i32; 3]) {
    let mut all = REDSTONE.lock().unwrap();
    if !all.iter().any(|(d, p)| d == dimension && *p == pos) {
        all.push((dimension.to_owned(), pos));
    }
}

/// Whether the block at `pos` heard a neighbour change since it last asked.
pub fn take_redstone_change(dimension: &str, pos: [i32; 3]) -> bool {
    let mut all = REDSTONE.lock().unwrap();
    let before = all.len();
    all.retain(|(d, p)| !(d == dimension && *p == pos));
    all.len() != before
}
pub mod brass_tunnel;
