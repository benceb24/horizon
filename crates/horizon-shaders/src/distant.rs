//! Distant Horizons' programs: how a pack draws Horizon's far terrain (LOD tiles) with its
//! `dh_terrain` and `dh_water` programs, as the public Iris ShaderDoc page `dh-support.md`
//! describes them and as packs written for it expect (read from the packs' own code, not from
//! a loader's).
//!
//! - The programs: `dh_terrain` draws far solid terrain before `gbuffers_terrain`, `dh_water`
//!   far translucent terrain before `gbuffers_water`, into the same buffers, with depth of
//!   their own (`dhDepthTex0`/`dhDepthTex`, `dhDepthTex1`) under their own projection
//!   (`dhProjection`, `dhNearPlane`, `dhFarPlane`). A pack with neither keeps far terrain in its
//!   ordinary terrain programs.
//! - `DISTANT_HORIZONS` is defined for every program and property file while far terrain is
//!   on and the pack has one of the programs.
//! - `dhMaterialId`: the far quad's material, one of the `DH_BLOCK_*` constants
//!   ([`crate::macros::DH_BLOCK_MATERIALS`]), worked out here from the quad's sprite.

use crate::Pack;
use crate::macros::DH_BLOCK_MATERIALS;

/// The programs that draw far terrain: solid, then translucent.
pub const DH_PROGRAMS: [&str; 2] = ["dh_terrain", "dh_water"];

/// The vertex input naming a far quad's material (`DH_BLOCK_*`).
pub const DH_MATERIAL_ID: &str = "dhMaterialId";

/// Whether the pack's program folder `folder` (`""` for `shaders` itself) has a program that
/// draws far terrain: then, with far terrain on, the pack gets `DISTANT_HORIZONS`.
pub fn has_distant_horizons(pack: &Pack, folder: &str) -> bool {
    DH_PROGRAMS.iter().any(|name| {
        ["vsh", "fsh"].iter().all(|ext| match folder {
            "" => pack.exists(&format!("{name}.{ext}")),
            f => pack.exists(&format!("{f}/{name}.{ext}")),
        })
    })
}

/// The `DH_BLOCK_*` value of the material named `name`.
fn material(name: &str) -> i32 {
    DH_BLOCK_MATERIALS
        .iter()
        .position(|m| *m == name)
        .unwrap_or_else(|| panic!("no DH material {name}")) as i32
}

/// The `DH_BLOCK_*` material of a far quad drawn with the block sprite `sprite`
/// (`minecraft:block/oak_leaves`, `block/stone`...). Horizon's far tiles keep a sprite per quad,
/// not a block, so the material is read from the sprite's name, after Distant Horizons'
/// published material list: water, lava, leaves, grass, snow, sand, terracotta, the Nether's
/// stones, deepslate, wood, metal, dirt and stone, `ILLUMINATED` for blocks that give light,
/// and `UNKNOWN` for the rest.
pub fn sprite_material(sprite: &str) -> i32 {
    let name = sprite.rsplit(['/', ':']).next().unwrap_or(sprite);
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let kind = if has(&["water", "bubble_column"]) {
        "WATER"
    } else if has(&["lava", "magma"]) {
        "LAVA"
    } else if has(&[
        "glowstone",
        "sea_lantern",
        "shroomlight",
        "froglight",
        "jack_o_lantern",
        "lantern",
        "torch",
        "redstone_lamp_on",
        "glow_lichen",
        "end_rod",
        "beacon",
        "campfire",
        "fire",
        "crying_obsidian",
    ]) {
        "ILLUMINATED"
    } else if has(&["leaves", "wart_block"]) {
        "LEAVES"
    } else if has(&["snow", "ice"]) {
        "SNOW"
    } else if has(&["grass", "fern", "moss_block", "moss_carpet"]) {
        "GRASS"
    } else if has(&["terracotta"]) {
        "TERRACOTTA"
    } else if has(&["deepslate"]) {
        "DEEPSLATE"
    } else if has(&[
        "netherrack",
        "nether_brick",
        "nylium",
        "basalt",
        "blackstone",
        "soul_sand",
        "soul_soil",
        "nether_gold_ore",
        "nether_quartz_ore",
    ]) {
        "NETHER_STONE"
    } else if has(&["sand", "gravel"]) {
        "SAND"
    } else if has(&[
        "_log",
        "_wood",
        "planks",
        "_stem",
        "hyphae",
        "bamboo",
        "mushroom_block",
    ]) {
        "WOOD"
    } else if has(&[
        "iron_block",
        "gold_block",
        "copper",
        "netherite_block",
        "anvil",
        "iron_bars",
        "chain",
    ]) {
        "METAL"
    } else if has(&[
        "dirt", "podzol", "mycelium", "mud", "farmland", "clay", "rooted",
    ]) {
        "DIRT"
    } else if has(&[
        "stone",
        "andesite",
        "diorite",
        "granite",
        "calcite",
        "tuff",
        "_ore",
        "bricks",
        "obsidian",
        "dripstone",
        "prismarine",
        "purpur",
        "quartz",
    ]) {
        "STONE"
    } else {
        "UNKNOWN"
    };
    material(kind)
}

/// Each sprite layer's `DH_BLOCK_*` material, by layer, from the sprites' names and layers
/// (`sprite_material`); layers no sprite names stay `UNKNOWN`.
pub fn layer_materials<'a>(layers: impl IntoIterator<Item = (&'a str, u32)>) -> Vec<i32> {
    let mut materials = Vec::new();
    for (name, layer) in layers {
        let layer = layer as usize;
        if materials.len() <= layer {
            materials.resize(layer + 1, 0);
        }
        materials[layer] = sprite_material(name);
    }
    materials
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(sprite: &str) -> &'static str {
        DH_BLOCK_MATERIALS[sprite_material(sprite) as usize]
    }

    #[test]
    fn sprites_map_onto_distant_horizons_materials() {
        for (sprite, kind) in [
            ("minecraft:block/water_still", "WATER"),
            ("minecraft:block/lava_flow", "LAVA"),
            ("minecraft:block/oak_leaves", "LEAVES"),
            ("minecraft:block/grass_block_top", "GRASS"),
            ("minecraft:block/grass_block_snow", "SNOW"),
            ("minecraft:block/stone", "STONE"),
            ("minecraft:block/deepslate_iron_ore", "DEEPSLATE"),
            ("minecraft:block/glowstone", "ILLUMINATED"),
            ("minecraft:block/sandstone_top", "SAND"),
            ("minecraft:block/white_terracotta", "TERRACOTTA"),
            ("minecraft:block/netherrack", "NETHER_STONE"),
            ("minecraft:block/spruce_log_top", "WOOD"),
            ("minecraft:block/iron_block", "METAL"),
            ("minecraft:block/coarse_dirt", "DIRT"),
            ("minecraft:block/white_wool", "UNKNOWN"),
            ("block/end_stone", "STONE"),
        ] {
            assert_eq!(named(sprite), kind, "{sprite}");
        }
    }

    #[test]
    fn layers_without_a_sprite_stay_unknown() {
        let materials = layer_materials([
            ("minecraft:block/oak_leaves", 2),
            ("minecraft:block/water_still", 0),
        ]);
        assert_eq!(materials, [12, 0, 1]);
    }

    #[test]
    fn only_a_folder_with_a_dh_program_has_distant_horizons() {
        let files = crate::pack::tests::zip(&[
            ("shaders/world0/dh_terrain.vsh", "void main() {}"),
            ("shaders/world0/dh_terrain.fsh", "void main() {}"),
            ("shaders/world-1/dh_water.vsh", "void main() {}"),
            ("shaders/gbuffers_terrain.vsh", "void main() {}"),
            ("shaders/gbuffers_terrain.fsh", "void main() {}"),
        ]);
        let pack = Pack::from_zip_bytes("dh.zip", files).unwrap();
        assert!(has_distant_horizons(&pack, "world0"));
        // Half a program is none.
        assert!(!has_distant_horizons(&pack, "world-1"));
        assert!(!has_distant_horizons(&pack, ""));
    }
}
