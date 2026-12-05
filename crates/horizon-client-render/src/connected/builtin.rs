//! Connected glass without a resource pack: Video Settings' "Connected Textures" (Horizon's,
//! off by default, as it changes the vanilla look). With it on, glass, tinted glass and the 16
//! stained glasses (and the panes that show their texture) join into one pane, as Continuity's
//! built-in "Default Connected Textures" pack does.
//!
//! No art is shipped: each block's 5 `ctm_compact` tiles are cut from the active packs' own
//! texture at load, its border frame dropped on the joined sides, and its rule is an ordinary
//! `optifine/ctm` rule added beside the packs' own ones, so the CTM path draws it. A pack with its
//! own rule for one of these blocks (or its pane, or its texture) keeps it: that block gets no
//! built-in rule.

use crate::resource_source::ResourceSource;
use crate::sprites::Sprites;
use horizon_optifine::Properties;
use horizon_optifine::ctm::{self, Rule};
use std::sync::atomic::{AtomicBool, Ordering};

/// The `connectedTextures` setting, for resources loaded from now on.
static ON: AtomicBool = AtomicBool::new(false);

/// Sets `connectedTextures`; true if that changes it, when resources must load again.
pub fn set(on: bool) -> bool {
    ON.swap(on, Ordering::Relaxed) != on
}

/// The `connectedTextures` setting.
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// The blocks given connected textures, by id path; each one's texture is `block/<name>`.
fn blocks() -> impl Iterator<Item = String> {
    ["glass", "tinted_glass"]
        .into_iter()
        .map(str::to_owned)
        .chain(COLORS.iter().map(|c| format!("{c}_stained_glass")))
}

/// Where the built-in rules seem to live: their tiles are named beside them (`0.png`..`4.png`)
/// and are never read from a file ([`Sprites::provide_derived`] has them ready).
fn rule_path(block: &str) -> String {
    format!("assets/minecraft/optifine/ctm/horizon_builtin/{block}/{block}.properties")
}

/// The connected-texture rules a load uses: the active packs' (`source`), with the built-in ones
/// when the setting is on. What they match by name keeps a layer of its own in `sprites`
/// ([`Sprites::keep_apart`]), so this comes before the models insert their textures.
pub fn rules(source: &ResourceSource, sprites: &mut Sprites) -> Vec<Rule> {
    let mut rules = ctm::load(source);
    if enabled() {
        add(&mut rules, sprites);
    }
    sprites.keep_apart(super::ConnectedTextures::matched_sprites(&rules));
    rules
}

/// Adds the built-in rules to `rules` (the active packs' own, from [`ctm::load`]) and makes their
/// tiles ready in `sprites`. Keeps `rules` in [`ctm::sort`]'s order.
fn add(rules: &mut Vec<Rule>, sprites: &mut Sprites) {
    let before = rules.len();
    for block in blocks() {
        let sprite = format!("assets/minecraft/textures/block/{block}.png");
        let ids = [
            format!("minecraft:{block}"),
            format!("minecraft:{block}_pane"),
        ];
        let packs_own = rules[..before]
            .iter()
            .any(|r| r.matches_tile(&sprite) || r.match_blocks.iter().any(|m| ids.contains(&m.id)));
        if packs_own {
            continue;
        }
        let path = rule_path(block.as_str());
        let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
        let names: Vec<String> = (0..5).map(|i| format!("{dir}/{i}.png")).collect();
        if let Err(e) = sprites.provide_derived(
            &format!("minecraft:block/{block}"),
            &names,
            |i, pixels, side| compact_tile(pixels, side, i),
        ) {
            log::warn!("Horizon: built-in connected textures for {block}: {e}");
            continue;
        }
        // `matchTiles` joins faces by sprite: a glass block and the panes of the same glass.
        let text = format!("matchTiles=minecraft:block/{block}\nmethod=ctm_compact\ntiles=0-4\n");
        match Rule::parse(&path, &Properties::parse(&text)) {
            Ok(Some(rule)) => rules.push(rule),
            other => log::warn!("Horizon: built-in connected textures for {block}: {other:?}"),
        }
    }
    ctm::sort(rules);
}

/// `ctm_compact` tile `tile` (0-4) of a square texture `side` texels wide, `pixels` RGBA: 0 the
/// texture as it is, 1 with no border, 2 with only its left and right borders, 3 with only its
/// top and bottom ones, 4 with only the corners of its border
/// ([`horizon_optifine::ctm::connect::compact_quarters`]). A dropped border takes the texel just
/// inside it, so a pane's fill (stained glass's tint, glass's clear middle) runs on unbroken.
/// The border is a sixteenth of the side, a texel at 16x16.
pub fn compact_tile(pixels: &[u8], side: u32, tile: usize) -> Vec<u8> {
    let border = (side / 16).max(1);
    let (drop_sides, drop_ends, keep_corners) = match tile {
        1 => (true, true, false),
        2 => (false, true, false),
        3 => (true, false, false),
        4 => (true, true, true),
        _ => (false, false, false),
    };
    let edge = |v: u32| v < border || v >= side - border;
    let inside = |v: u32| v.clamp(border, side - 1 - border);
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..side {
        for x in 0..side {
            let (mut sx, mut sy) = (x, y);
            if !(keep_corners && edge(x) && edge(y)) {
                if drop_sides {
                    sx = inside(x);
                }
                if drop_ends {
                    sy = inside(y);
                }
            }
            let at = ((sy * side + sx) * 4) as usize;
            out.extend_from_slice(&pixels[at..at + 4]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16x16 texture: a border frame of `B`, a fill of `F`, and one mark `M` just inside the
    /// top-left corner. Returns its texels as letters, row by row.
    fn letters(pixels: &[u8]) -> Vec<String> {
        pixels
            .chunks(16 * 4)
            .map(|row| {
                row.chunks(4)
                    .map(|p| match p[0] {
                        1 => 'B',
                        2 => 'F',
                        3 => 'M',
                        _ => '?',
                    })
                    .collect()
            })
            .collect()
    }

    fn framed() -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..16 {
            for x in 0..16 {
                let v = match (x, y) {
                    (1, 1) => 3,
                    _ if x == 0 || y == 0 || x == 15 || y == 15 => 1,
                    _ => 2,
                };
                out.extend_from_slice(&[v, 0, 0, 255]);
            }
        }
        out
    }

    #[test]
    fn compact_tiles_drop_the_border_on_joined_sides() {
        let src = framed();
        let fill = "F".repeat(14);
        // 0: as it is.
        assert_eq!(compact_tile(&src, 16, 0), src);
        // 1: no border at all; the rim takes the texel inside it (the mark spreads to the corner).
        let none = letters(&compact_tile(&src, 16, 1));
        assert_eq!(none[0], format!("MM{fill}"));
        assert_eq!(none[8], "F".repeat(16));
        assert_eq!(none[15], "F".repeat(16));
        // 2: left and right borders only.
        let sides = letters(&compact_tile(&src, 16, 2));
        assert_eq!(sides[0], format!("BM{}B", "F".repeat(13)));
        assert_eq!(sides[15], format!("B{fill}B"));
        assert_eq!(sides[8], format!("B{fill}B"));
        // 3: top and bottom borders only.
        let ends = letters(&compact_tile(&src, 16, 3));
        assert_eq!(ends[0], "B".repeat(16));
        assert_eq!(ends[8], "F".repeat(16));
        assert_eq!(ends[1][..2], *"MM");
        // 4: only the border's four corner texels.
        let corners = letters(&compact_tile(&src, 16, 4));
        assert_eq!(corners[0], format!("BM{}B", "F".repeat(13)));
        assert_eq!(corners[8], "F".repeat(16));
        assert_eq!(corners[15], format!("B{fill}B"));
    }

    #[test]
    fn a_wider_texture_drops_a_wider_border() {
        // 32x32: a 2-texel border (value 1) around a fill (value 2).
        let px: Vec<u8> = (0..32 * 32)
            .flat_map(|i| {
                let (x, y) = (i % 32, i / 32);
                let v = if x < 2 || y < 2 || x >= 30 || y >= 30 {
                    1
                } else {
                    2
                };
                [v, 0, 0, 255]
            })
            .collect();
        assert!(compact_tile(&px, 32, 1).chunks(4).all(|p| p[0] == 2));
    }

    /// A pack holding only a framed 16x16 `glass.png` (no rules of its own): with the setting on,
    /// two glass blocks side by side draw generated tiles that join; off, glass is vanilla's.
    #[test]
    fn the_setting_joins_two_glass_blocks() {
        use crate::connected::Pick;
        use crate::connected::TileLayer;
        use horizon_assets::resource_source::Resource;
        use horizon_optifine::ctm::connect::Face;
        use horizon_world::registry::{BlockRegistry, BlockStateId};

        let texture = framed();
        let mut png_bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_bytes, 16, 16);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&texture)
                .unwrap();
        }
        let source = ResourceSource::indexed(
            [(
                "assets/minecraft/textures/block/glass.png".to_owned(),
                Resource::bytes(png_bytes),
            )]
            .into(),
        );
        let registry = BlockRegistry::from_facts_json(
            br#"{"defaults":{"minecraft:air":0,"minecraft:glass":1},"states":[
                ["air",true,false,"","minecraft:air"],
                ["glass",false,false,"","minecraft:glass"]]}"#
                .as_slice(),
        )
        .unwrap();
        // Two glass blocks, at x 0 and 1.
        let neighbour = |at: [i32; 3]| u32::from(matches!(at, [0 | 1, 0, 0]));
        let load = |on: bool| {
            set(on);
            let mut sprites = Sprites::new(source.clone());
            let rules = rules(&source, &mut sprites);
            // The models' turn: glass's own sprite.
            let glass = sprites.insert("minecraft:block/glass").unwrap();
            let connected = super::super::ConnectedTextures::load(
                &source,
                rules,
                &registry,
                &mut sprites,
                |state, _| (state == BlockStateId(1)).then_some(glass),
            );
            sprites.finish();
            let picks = [0, 1].map(|x| {
                connected.pick(
                    1,
                    glass as u16,
                    Face::North,
                    [x, 0, 0],
                    |[dx, dy, dz]| neighbour([x + dx, dy, dz]),
                    || None,
                    || None,
                    |_| {},
                )
            });
            (sprites, picks)
        };

        let (sprites, picks) = load(true);
        set(false);
        assert_eq!(sprites.size, 16);
        // A layer's pixels, as the tile it is.
        let tile_of = |layer: TileLayer| {
            let TileLayer::Layer { layer, .. } = layer else {
                panic!("{layer:?} is no tile");
            };
            let at = layer as usize * 16 * 16 * 4;
            let pixels = &sprites.pixels[at..at + 16 * 16 * 4];
            (0..5)
                .find(|&t| compact_tile(&texture, 16, t) == pixels)
                .expect("a generated tile")
        };
        let quarters = picks.map(|pick| match pick {
            Pick::Quarters(q) => q.map(tile_of),
            other => panic!("{other:?} isn't the compact tiles"),
        });
        // Each block keeps its frame on its free side and draws tile 3 (no left and right
        // border) on the side joined to the other: no seam between them, mirrored.
        let (a, b) = ([3, 0, 3, 0], [0, 3, 0, 3]);
        assert!(quarters == [a, b] || quarters == [b, a], "{quarters:?}");

        let (_, picks) = load(false);
        assert_eq!(picks, [Pick::Keep; 2]);
    }
}
