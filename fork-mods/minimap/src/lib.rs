//! Minimap: the corner map the game draws (`native_minimap`: vanilla's map colours with the map
//! item's height shading, the floor around the player underground, one cached tile per loaded
//! chunk), switched on with the options the built-in extra had: corner, size, zoom, rotation and
//! shape, on its page in Options > Mods. A WebAssembly mod, built against this checkout's API.
use mod_api::{ClientHost, Corner, Hooks, MinimapEvent, RegistrationContext, Registrar, SettingSpec};

/// The mod's id: its settings folder.
pub const ID: &str = "minimap";

/// The corners in the order the corner setting lists them.
pub const CORNERS: [Corner; 4] = [
    Corner::TopLeft,
    Corner::TopRight,
    Corner::BottomLeft,
    Corner::BottomRight,
];
/// The sizes in GUI pixels (small, medium, large), as the built-in extra had.
pub const SIZES: [f32; 3] = [64.0, 96.0, 128.0];
/// The zooms in blocks per pixel, as the built-in extra had.
pub const ZOOMS: [f32; 4] = [0.5, 1.0, 2.0, 4.0];

/// The settings on Minimap's page in Options > Mods.
pub fn settings() -> [SettingSpec; 5] {
    [
        SettingSpec::choice(
            "corner",
            "minimap.setting.corner",
            [
                "minimap.corner.top_left",
                "minimap.corner.top_right",
                "minimap.corner.bottom_left",
                "minimap.corner.bottom_right",
            ],
            1,
        ),
        SettingSpec::choice(
            "size",
            "minimap.setting.size",
            [
                "minimap.size.small",
                "minimap.size.medium",
                "minimap.size.large",
            ],
            1,
        ),
        SettingSpec::choice(
            "zoom",
            "minimap.setting.zoom",
            [
                "minimap.zoom.half",
                "minimap.zoom.one",
                "minimap.zoom.two",
                "minimap.zoom.four",
            ],
            1,
        )
        .tooltip("minimap.setting.zoom.tooltip"),
        SettingSpec::toggle("rotate", "minimap.setting.rotate", false)
            .tooltip("minimap.setting.rotate.tooltip"),
        SettingSpec::toggle("round", "minimap.setting.round", false),
    ]
}

/// The map for the chosen settings (indexes into the lists above; out of range: the default).
pub fn map(corner: u32, size: u32, zoom: u32, rotate: bool, round: bool) -> mod_api::Minimap {
    let pick = |i: u32, len: usize, default: usize| {
        if (i as usize) < len { i as usize } else { default }
    };
    mod_api::Minimap {
        corner: CORNERS[pick(corner, CORNERS.len(), 1)],
        size: SIZES[pick(size, SIZES.len(), 1)],
        blocks_per_pixel: ZOOMS[pick(zoom, ZOOMS.len(), 1)],
        rotate,
        round,
    }
}

#[derive(Default)]
struct Minimap;

#[mod_api::horizon_mod]
impl Hooks for Minimap {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for setting in settings() {
            // Only a malformed spec is refused, and the tests check every spec.
            let _ = r.register_setting(setting);
        }
    }

    fn minimap(&self, host: &dyn ClientHost, _: &mut MinimapEvent) -> Option<mod_api::Minimap> {
        if !host.on(ID) {
            return None;
        }
        Some(map(
            host.setting_choice("corner").unwrap_or(1),
            host.setting_choice("size").unwrap_or(1),
            host.setting_choice("zoom").unwrap_or(1),
            host.setting_bool("rotate").unwrap_or(false),
            host.setting_bool("round").unwrap_or(false),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_one_the_game_takes() {
        for setting in settings() {
            assert_eq!(setting.check(), Ok(()), "{}", setting.key);
        }
    }

    #[test]
    fn the_defaults_are_the_built_in_extras_and_bad_indexes_fall_back_to_them() {
        let default = map(1, 1, 1, false, false);
        assert_eq!(default.corner, Corner::TopRight);
        assert_eq!(default.size, 96.0);
        assert_eq!(default.blocks_per_pixel, 1.0);
        assert_eq!(map(9, 9, 9, false, false), default);
        let picked = map(2, 2, 3, true, true);
        assert_eq!(
            (picked.corner, picked.size, picked.blocks_per_pixel, picked.rotate, picked.round),
            (Corner::BottomLeft, 128.0, 4.0, true, true)
        );
    }
}
