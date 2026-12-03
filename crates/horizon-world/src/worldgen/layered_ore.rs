//! `horizon:layered_ore`: a ball of stone bands, the layout of Create's
//! `create:layered_ore` (`LayeredOreFeature`, MIT) that the striated stones
//! use. A pattern is picked, its layers are rolled into bands of random
//! thickness across a tilted axis, the band edges wobble with simplex noise
//! and the ball's rim with a second noise. Cells are written straight into the
//! sections, as vanilla's ore feature does (`BulkSectionAccess`).
//!
//! The configuration is Create's, flattened as 26.3 flattens features:
//! `layer_patterns` (a list of patterns, each a list of layers `{targets,
//! min_size, max_size, weight}`, `targets` a list of alternatives, each a list
//! of ore targets `{target, state}`), `size` (0 to 64) and
//! `discard_chance_on_air_exposure` (0 to 1).
use super::{
    DecodeError, Object,
    block_feature::{BlockReplacements, FeatureBlockBindings, decode_targets},
    density::identifier,
    feature::FeatureWorld,
    feature_graph::FeatureExecutionError,
    int_range, number_text,
    placement::PlacementContext,
    required,
};
use crate::heightmap::HeightmapType;
use crate::registry::BlockStateId;
use horizon_core::{
    geometry::{Direction, trig},
    noise::SimplexNoise,
    random::RandomSource,
};

/// `LayeredOreFeature`'s constants.
const MAX_LAYER_DISPLACEMENT: f32 = 1.75;
const NOISE_FREQUENCY: f32 = 0.125;

#[derive(Clone, Debug)]
struct Layer {
    /// The alternatives one cell rolls from (`Layer.rollBlock`).
    targets: Vec<BlockReplacements>,
    min_size: i32,
    max_size: i32,
    weight: i32,
}

#[derive(Clone, Debug)]
pub struct LayeredOreFeature {
    patterns: Vec<Vec<Layer>>,
    size: i32,
    discard: f32,
    air: [BlockStateId; 3],
}

impl LayeredOreFeature {
    pub fn from_json(json: &str, bindings: &FeatureBlockBindings<'_>) -> Result<Self, DecodeError> {
        Self::decode(json, bindings, 0, &mut 65536)
    }
    pub(crate) fn decode(
        json: &str,
        bindings: &FeatureBlockBindings<'_>,
        depth: usize,
        remaining: &mut usize,
    ) -> Result<Self, DecodeError> {
        let object: Object = serde_json::from_str(json)?;
        let kind = identifier(&serde_json::from_str::<String>(
            required(&object, "type")?.get(),
        )?)?;
        if kind != "horizon:layered_ore" {
            return Err(DecodeError::Field("layered ore type"));
        }
        let size = int_range(required(&object, "size")?, "layered ore size", 0, 64)?;
        let discard: f32 = number_text(required(&object, "discard_chance_on_air_exposure")?)?
            .parse()
            .map_err(|_| DecodeError::Field("layered ore air exposure"))?;
        if !(0.0..=1.0).contains(&discard) || discard.is_sign_negative() {
            return Err(DecodeError::Field("layered ore air exposure"));
        }
        let raw_patterns: Vec<Vec<Box<serde_json::value::RawValue>>> =
            serde_json::from_str(required(&object, "layer_patterns")?.get())?;
        let mut patterns = Vec::with_capacity(raw_patterns.len());
        for raw_layers in raw_patterns {
            let mut layers = Vec::with_capacity(raw_layers.len());
            for raw in raw_layers {
                let layer: Object = serde_json::from_str(raw.get())?;
                let alternatives: Vec<Box<serde_json::value::RawValue>> =
                    serde_json::from_str(required(&layer, "targets")?.get())?;
                let targets = alternatives
                    .iter()
                    .map(|list| {
                        let wrapped: Object =
                            serde_json::from_str(&format!(r#"{{"targets":{}}}"#, list.get()))?;
                        decode_targets(&wrapped, bindings, depth + 1, remaining)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let range = |name, what| int_range(required(&layer, name)?, what, 0, i32::MAX);
                let layer = Layer {
                    targets,
                    min_size: range("min_size", "layer min size")?,
                    max_size: range("max_size", "layer max size")?,
                    weight: range("weight", "layer weight")?,
                };
                if layer.targets.is_empty() {
                    return Err(DecodeError::Field("layer targets"));
                }
                layers.push(layer);
            }
            patterns.push(layers);
        }
        Ok(Self {
            patterns,
            size,
            discard,
            air: bindings.air,
        })
    }

    pub fn place<W: FeatureWorld + PlacementContext>(
        &self,
        world: &mut W,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> Result<bool, FeatureExecutionError<W::Error>> {
        if self.patterns.is_empty() {
            return Ok(false);
        }
        let pattern = &self.patterns[random.next_int_bound(self.patterns.len() as i32)? as usize];
        let size = self.size + 1;
        let radius = self.size as f32 * 0.5;
        let radius_bound = radius.ceil() as i32 - 1;
        let [x0, y0, z0] = origin;
        let floor = world
            .height(HeightmapType::OceanFloorWg, x0, z0)
            .map_err(FeatureExecutionError::Query)?;
        if y0 >= floor {
            return Ok(false);
        }

        // The bands, `LayerPattern.rollNext` never repeating the last one.
        let mut temp: Vec<(usize, f32)> = Vec::new();
        let mut total = 0.0f32;
        let mut current: Option<usize> = None;
        while total < size as f32 {
            let next = roll_next(pattern, current, random)?;
            let layer = &pattern[next];
            let thickness = between(random, layer.min_size as f32, layer.max_size as f32);
            temp.push((next, thickness));
            total += thickness;
            current = Some(next);
        }
        // (layer, radial threshold, ramp start), sorted by ramp start.
        let mut resolved: Vec<(usize, f32, f32)> = Vec::with_capacity(temp.len());
        let mut cumulative = -(total - size as f32) * random.next_float();
        for (layer, thickness) in temp {
            let ramp_start = if resolved.is_empty() {
                f32::NEG_INFINITY
            } else {
                cumulative * (2.0 / size as f32) - 1.0
            };
            cumulative += thickness;
            if cumulative < 0.0 {
                continue;
            }
            let threshold = between(random, 0.5, 1.0);
            resolved.push((layer, threshold, ramp_start));
        }

        let gy = horizon_core::jmath::cbrt(f64::from(between(random, -1.0, 1.0))) as f32;
        let xz_rescale = (1.0 - gy * gy).sqrt();
        let theta = random.next_float() * (std::f64::consts::PI as f32 * 2.0);
        let gx = trig::cos(f64::from(theta)) * xz_rescale;
        let gz = trig::sin(f64::from(theta)) * xz_rescale;
        let displacement = SimplexNoise::new(random);
        let rim = SimplexNoise::new(random);
        let scale = f64::from(MAX_LAYER_DISPLACEMENT / size as f32);

        let mut placed = 0;
        for dz_block in -radius_bound..=radius_bound {
            let dz = dz_block as f32 * (1.0 / radius);
            if dz * dz > 1.0 {
                continue;
            }
            for dx_block in -radius_bound..=radius_bound {
                let dx = dx_block as f32 * (1.0 / radius);
                if dz * dz + dx * dx > 1.0 {
                    continue;
                }
                for dy_block in -radius_bound..=radius_bound {
                    let dy = dy_block as f32 * (1.0 / radius);
                    let distance = dz * dz + dx * dx + dy * dy;
                    let y = y0.wrapping_add(dy_block);
                    if distance > 1.0
                        || world
                            .outside_build_height(y)
                            .map_err(FeatureExecutionError::Query)?
                    {
                        continue;
                    }
                    let p = [x0.wrapping_add(dx_block), y, z0.wrapping_add(dz_block)];
                    let noise_at = |noise: &SimplexNoise| {
                        noise.get3_f64(
                            f64::from(p[0] as f32 * NOISE_FREQUENCY),
                            f64::from(p[1] as f32 * NOISE_FREQUENCY),
                            f64::from(p[2] as f32 * NOISE_FREQUENCY),
                        )
                    };
                    let ramp = gx * dx + gy * dy + gz * dz;
                    let ramp = (f64::from(ramp) + noise_at(&displacement) * scale) as f32;
                    let (layer, threshold, _) = resolved[band_of(&resolved, ramp)];
                    if distance > threshold {
                        continue;
                    }
                    // `Mth.map(noise, -1, 1, 0.75, 1)`.
                    let t = (noise_at(&rim) as f32 - -1.0) / (1.0 - -1.0);
                    let wobble = 0.75 + t * (1.0 - 0.75);
                    if distance > threshold * wobble {
                        continue;
                    }
                    let layer = &pattern[layer];
                    let targets = if layer.targets.len() == 1 {
                        &layer.targets[0]
                    } else {
                        &layer.targets[random.next_int_bound(layer.targets.len() as i32)? as usize]
                    };
                    if !world
                        .ensure_can_write(p)
                        .map_err(FeatureExecutionError::Query)?
                    {
                        continue;
                    }
                    let Some(state) = world
                        .section_block(p)
                        .map_err(FeatureExecutionError::Query)?
                    else {
                        continue;
                    };
                    for (rule, target) in targets {
                        if !rule.test(state, p, random) {
                            continue;
                        }
                        if !self.skip_air_check(random) && self.exposed(world, p)? {
                            continue;
                        }
                        if self.air.contains(target) {
                            continue;
                        }
                        world
                            .set_section_block(p, *target)
                            .map_err(FeatureExecutionError::Query)?;
                        placed += 1;
                        break;
                    }
                }
            }
        }
        Ok(placed > 0)
    }

    /// `LayeredOreFeature.shouldSkipAirCheck`.
    fn skip_air_check(&self, random: &mut impl RandomSource) -> bool {
        self.discard <= 0.0 || (self.discard < 1.0 && random.next_float() >= self.discard)
    }

    /// `OreFeature.isAdjacentToAir` through the section access.
    fn exposed<W: FeatureWorld + PlacementContext>(
        &self,
        world: &mut W,
        p: [i32; 3],
    ) -> Result<bool, FeatureExecutionError<W::Error>> {
        for direction in Direction::ALL {
            let n = direction.normal();
            let q = std::array::from_fn(|i| p[i].wrapping_add(n[i]));
            let neighbor = world
                .section_block(q)
                .map_err(FeatureExecutionError::Query)?
                .unwrap_or(self.air[0]);
            if self.air.contains(&neighbor) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// `Mth.randomBetween`.
fn between(random: &mut impl RandomSource, min: f32, max: f32) -> f32 {
    random.next_float() * (max - min) + min
}

/// `LayerPattern.rollNext`: a weighted pick among the layers other than the
/// previous one (compared by identity, as Create does).
fn roll_next(
    pattern: &[Layer],
    previous: Option<usize>,
    random: &mut impl RandomSource,
) -> Result<usize, horizon_core::random::InvalidBound> {
    let total: i32 = (pattern.iter().enumerate())
        .filter(|(i, _)| Some(*i) != previous)
        .map(|(_, layer)| layer.weight)
        .sum();
    let mut rolled = random.next_int_bound(total)?;
    for (i, layer) in pattern.iter().enumerate() {
        if Some(i) == previous {
            continue;
        }
        rolled -= layer.weight;
        if rolled < 0 {
            return Ok(i);
        }
    }
    // Create returns null here and fails on it; only zero weights get here,
    // which `next_int_bound(0)` already refused.
    Err(horizon_core::random::InvalidBound)
}

/// `Collections.binarySearch` over the bands' ramp starts (`Float.compare`),
/// then `-2 - index` for a miss: the band whose start is the last at or
/// below `ramp`.
fn band_of(resolved: &[(usize, f32, f32)], ramp: f32) -> usize {
    let (mut low, mut high) = (0i32, resolved.len() as i32 - 1);
    let found = loop {
        if low > high {
            break -(low + 1);
        }
        let mid = ((low + high) as u32 >> 1) as i32;
        match java_float_compare(resolved[mid as usize].2, ramp) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid - 1,
            std::cmp::Ordering::Equal => break mid,
        }
    };
    (if found < 0 { -2 - found } else { found }) as usize
}

/// `Float.compare`: `<` and `>` first, then `floatToIntBits` as ints
/// (-0 below +0, NaN above everything).
fn java_float_compare(a: f32, b: f32) -> std::cmp::Ordering {
    let bits = |f: f32| {
        if f.is_nan() {
            0x7fc0_0000
        } else {
            f.to_bits() as i32
        }
    };
    if a < b {
        std::cmp::Ordering::Less
    } else if a > b {
        std::cmp::Ordering::Greater
    } else {
        bits(a).cmp(&bits(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::BlockRegistry;
    use crate::worldgen::{anchor::WorldGenerationContext, placement::PlacementQueryError};
    use horizon_core::random::LegacyRandom;
    use std::collections::{BTreeMap, BTreeSet};

    fn registry() -> &'static BlockRegistry {
        let names = [
            "minecraft:air",
            "minecraft:cave_air",
            "minecraft:void_air",
            "minecraft:stone",
            "minecraft:dirt",
            "minecraft:granite",
            "minecraft:andesite",
            "minecraft:calcite",
        ];
        let rows: Vec<_> = (names.iter())
            .map(|n| serde_json::json!([n, n.ends_with("air"), false, "", {"id": n, "properties": {}}]))
            .collect();
        let defaults: BTreeMap<_, _> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let facts = serde_json::json!({"states": rows, "defaults": defaults});
        Box::leak(Box::new(
            BlockRegistry::from_facts_json(facts.to_string().as_bytes()).unwrap(),
        ))
    }

    /// Stone up to y 63 (the ocean floor), air above, one dirt block the
    /// feature must not replace.
    struct World {
        registry: &'static BlockRegistry,
        written: BTreeMap<[i32; 3], BlockStateId>,
    }
    impl World {
        fn id(&self, name: &str) -> BlockStateId {
            self.registry.default_state(name).unwrap()
        }
        fn at(&self, p: [i32; 3]) -> BlockStateId {
            if let Some(s) = self.written.get(&p) {
                return *s;
            }
            match p {
                [0, 41, 0] => self.id("minecraft:dirt"),
                [_, y, _] if y <= 63 => self.id("minecraft:stone"),
                _ => self.id("minecraft:air"),
            }
        }
    }
    impl FeatureWorld for World {
        type Error = PlacementQueryError;
        fn block(&mut self, p: [i32; 3]) -> Result<BlockStateId, Self::Error> {
            Ok(self.at(p))
        }
        fn set_block(&mut self, p: [i32; 3], s: BlockStateId, _: i32) -> Result<bool, Self::Error> {
            self.written.insert(p, s);
            Ok(true)
        }
    }
    impl PlacementContext for World {
        fn generation(&self) -> WorldGenerationContext {
            WorldGenerationContext::new(-64, 384, 63)
        }
        fn min_y(&mut self) -> Result<i32, PlacementQueryError> {
            Ok(-64)
        }
        fn max_y(&mut self) -> Result<i32, PlacementQueryError> {
            Ok(319)
        }
        fn height(&mut self, _: HeightmapType, _: i32, _: i32) -> Result<i32, PlacementQueryError> {
            Ok(64)
        }
        fn block_state(&mut self, p: [i32; 3]) -> Result<BlockStateId, PlacementQueryError> {
            Ok(self.at(p))
        }
        fn set_section_block(
            &mut self,
            p: [i32; 3],
            s: BlockStateId,
        ) -> Result<(), PlacementQueryError> {
            self.written.insert(p, s);
            Ok(())
        }
    }

    fn layer(block: &str, weight: i32) -> serde_json::Value {
        let target = |block: &str| {
            serde_json::json!({"state": block, "target": {"predicate_type": "minecraft:block_match",
                "block": "minecraft:stone"}})
        };
        serde_json::json!({"targets": [[target(block)]], "min_size": 2, "max_size": 4, "weight": weight})
    }

    fn feature() -> LayeredOreFeature {
        let json = serde_json::json!({
            "type": "horizon:layered_ore", "size": 16, "discard_chance_on_air_exposure": 0.0,
            "layer_patterns": [[layer("minecraft:granite", 2), layer("minecraft:andesite", 1),
                layer("minecraft:calcite", 1)]],
        });
        let bindings = FeatureBlockBindings::new(registry(), BTreeSet::new()).unwrap();
        LayeredOreFeature::from_json(&json.to_string(), &bindings).unwrap()
    }

    fn place(origin: [i32; 3], seed: i64) -> (bool, World) {
        let mut world = World {
            registry: registry(),
            written: BTreeMap::new(),
        };
        let placed = feature()
            .place(&mut world, &mut LegacyRandom::new(seed), origin)
            .unwrap();
        (placed, world)
    }

    #[test]
    fn a_ball_of_bands_replaces_only_its_targets_inside_its_radius() {
        let origin = [0, 40, 0];
        let (placed, world) = place(origin, 7);
        assert!(placed);
        let mut kinds = BTreeSet::new();
        for (p, state) in &world.written {
            let d: i32 = (0..3).map(|i| (p[i] - origin[i]).pow(2)).sum();
            // `size` 16: a radius of 8, cells out to `ceil(8) - 1` from the centre.
            assert!(d <= 64, "{p:?} lies outside the ball");
            assert!(p[1] <= 63, "{p:?} wasn't stone");
            assert_ne!(*p, [0, 41, 0], "dirt matches no target");
            kinds.insert(world.registry.state(*state).unwrap().name.clone());
        }
        // Bands: more than one of the pattern's layers, and enough cells to be a ball.
        assert!(kinds.len() >= 2, "{kinds:?}");
        assert!(world.written.len() > 200, "{}", world.written.len());
        // The same seed lays the same ball.
        assert_eq!(place(origin, 7).1.written, world.written);
    }

    #[test]
    fn nothing_is_placed_at_or_above_the_ocean_floor() {
        let (placed, world) = place([0, 64, 0], 7);
        assert!(!placed);
        assert!(world.written.is_empty());
    }

    #[test]
    fn bands_follow_create_s_ramp_lookup() {
        // `Collections.binarySearch` then `-2 - i`: the last band starting at or below the ramp.
        let bands = [(0, 0.0, f32::NEG_INFINITY), (1, 0.0, -0.25), (2, 0.0, 0.5)];
        assert_eq!(band_of(&bands, -0.9), 0);
        assert_eq!(band_of(&bands, -0.25), 1);
        assert_eq!(band_of(&bands, 0.1), 1);
        assert_eq!(band_of(&bands, 0.75), 2);
    }
}
