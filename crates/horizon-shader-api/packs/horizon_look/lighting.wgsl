// WP2: sunlight and soft shadows from the engine's `[shadow]` map.
//
// Vanilla's lit colour stays the base, so caves, block light and the night keep vanilla's
// look. Outdoors (high sky light) the light body darkens what it can't see to an ambient
// share and adds its own colour where it can.

override hl_shadows: bool = true;

// Interleaved gradient noise (Jimenez, "Next Generation Post Processing in Call of Duty:
// Advanced Warfare", 2014): 0..1 per pixel, moved on each frame while the engine's
// temporal resolve jitters the world, else a fixed pattern.
fn hl_noise(screen: vec2<f32>) -> f32 {
    var pixel = floor(screen * frame.resolution);
    if any(frame.jitter != vec2(0.0)) {
        pixel += 5.588238 * f32(frame.frame_index % 64u);
    }
    return fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

// How much of the light body reaches `position`, 0..1, from 4 taps on a disc turned by
// `noise`; 1 past the map. `fade` is 1 over the last fifth of the map around the camera.
fn hl_shadow(position: vec3<f32>, normal: vec3<f32>, noise: f32) -> vec2<f32> {
    let distance = frame.shadow_distance;
    let k = frame.shadow_distortion;
    let clip = frame.shadow_view_proj * vec4(position, 1.0);
    let camera = frame.shadow_view_proj * vec4(0.0, 0.0, 0.0, 1.0);
    // The camera is at most about 8 blocks from the map's centre: fade inside that margin,
    // around the camera, so the band doesn't jump when the map's centre does.
    let reach = 1.0 - 8.0 / distance;
    let around = max(abs(clip.x - camera.x), abs(clip.y - camera.y));
    let fade = smoothstep(0.8 * reach, reach, around);
    if fade >= 1.0 {
        return vec2(1.0, 1.0);
    }

    // One texel here in blocks: the centre's, widened by the distortion's slope.
    let stretch = (length(clip.xy) * k + 1.0 - k) / (1.0 - k);
    let texel = frame.shadow_center_texel * stretch * stretch;
    // The disc: soft near the camera, never under a texel and a half where texels grow.
    let radius = max(HL_SHADOW_SOFTNESS, 1.5 * texel);
    // Pushed off the surface by the disc's radius (every tap stays above a surface at any
    // slope) and toward the light by a texel, against acne at low sun.
    let lifted = position + normal * (radius + texel) + frame.light_direction * texel;
    let center = frame.shadow_view_proj * vec4(lifted, 1.0);
    let depth = min(center.z, 1.0);
    let spread = radius / distance;
    let angle = noise * 6.2831853;
    var lit = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let a = angle + f32(i) * 2.3999632;
        let r = spread * sqrt((f32(i) + 0.5) * 0.25);
        let xy = shadow_distort(center.xy + r * vec2(cos(a), sin(a)));
        let uv = vec2(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
        lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv, depth);
    }
    return vec2(lit * 0.25, fade);
}

// `lit` is vanilla's lit colour, `unlit` the same surface before the lightmap. `light` is
// block and sky light, `emission` the surface's own light (0..1), `foliage` true on leaves.
fn hl_light(
    lit: vec3<f32>,
    unlit: vec3<f32>,
    position: vec3<f32>,
    normal: vec3<f32>,
    light: vec2<f32>,
    screen: vec2<f32>,
    emission: f32,
    foliage: bool,
) -> vec3<f32> {
    if !hl_overworld_air() {
        return lit;
    }
    // Dawn and dusk warm what the open sky lights.
    let open = smoothstep(0.45, 0.9, light.y) * (1.0 - emission) * (1.0 - light.x * light.x);
    let daylight = hl_daylight();
    let dusk = mix(vec3(1.0), HL_DUSK_LIGHT, hl_twilight() * open * (1.0 - frame.rain)) *
        mix(vec3(1.0), HL_NIGHT_LIGHT, open * (1.0 - daylight));
    // The sky's fill reaches further under cover than direct light.
    let sky_seen = smoothstep(0.15, 0.85, light.y) * (1.0 - emission) * (1.0 - light.x * light.x);
    let warm_lit = lit * dusk + unlit * HL_SKY_FILL *
        (sky_seen * daylight * (1.0 - 0.7 * hl_twilight()) * (1.0 - 0.5 * frame.rain));
    let warm_unlit = unlit * dusk;
    let body = frame.light_direction;
    // The body fades in and out at the horizon, where the map turns from sun to moon.
    let night = frame.sun_direction.y < 0.0;
    let strength = smoothstep(0.0, 0.035, body.y) * (1.0 - 0.8 * frame.rain) *
        select(1.0, HL_MOON_SHARE, night);
    let outdoors = open * strength;
    let axis = max(abs(normal.x), max(abs(normal.y), abs(normal.z))) > 0.999;

    // Just after sunset and before sunrise the sun is under the horizon and casts no shadow, but
    // the glow where it is still lights what faces it, unshadowed.
    let below = 1.0 - smoothstep(-0.01, 0.035, frame.sun_direction.y);
    let afterglow = hl_twilight() * open * below * (1.0 - frame.rain);
    var glow = vec3(0.0);
    if afterglow > 0.0 {
        let sun = normalize(vec3(frame.sun_direction.x, 0.12, frame.sun_direction.z));
        let facing_sun = dot(normal, sun);
        let toward_sun = select(0.5 + 0.5 * abs(facing_sun), saturate(facing_sun), axis);
        glow = warm_unlit * HL_AFTERGLOW * (toward_sun * afterglow);
    }
    if outdoors <= 0.0 {
        return warm_lit + glow;
    }

    // A block face (normals snap to the axes) faces the light or not; anything else
    // (plants' crossed quads, models) takes light on both sides, as its normal follows the camera.
    let facing = dot(normal, body);
    // Leaves let light through: lit on both sides, and partly through their own shade.
    let toward = select(select(0.5 + 0.5 * abs(facing), saturate(facing), axis),
        HL_FOLIAGE_BACK + (1.0 - HL_FOLIAGE_BACK) * abs(facing), foliage);

    var sun = toward;
    if hl_shadows && frame.has_shadow == 1u && toward > 0.0 {
        let shadow = hl_shadow(position, normal, hl_noise(screen));
        let through = select(0.0, HL_FOLIAGE_THROUGH, foliage);
        sun *= mix(mix(shadow.x, 1.0, through), 1.0, shadow.y);
    }

    let color = select(mix(HL_SUN_COLOR, HL_LOW_SUN_COLOR, hl_twilight()), HL_MOON_COLOR, night);
    let shaded = warm_lit * mix(1.0, HL_SHADOW_AMBIENT, outdoors * (1.0 - sun));
    return shaded + warm_unlit * color * (sun * outdoors) + glow;
}
