// Waving leaves and plants (WP4).
// Small, slow displacement (<= 0.06 block even in rain) so block outlines
// fit and temporal upscalers (FSR 3.1 / MetalFX) do not leave ghost trails.

const HL_MAT_LEAVES: u32 = 10u;
const HL_MAT_PLANT_GROUND: u32 = 11u;
const HL_MAT_TALL_BOTTOM: u32 = 12u;
const HL_MAT_TALL_TOP: u32 = 13u;
const HL_MAT_VINES: u32 = 14u;
const HL_MAT_LILY_PAD: u32 = 15u;

// Off by default (the Medium preset): moving every corner of terrain costs about as much as
// the shadow map on a GPU bound by geometry (docs/horizon-shaders.md).
override hl_waving: bool = false;

fn vertex(input: VertexInput) -> vec3<f32> {
    if !hl_waving {
        return input.position;
    }
    let mat = input.material;
    if mat < HL_MAT_LEAVES || mat > HL_MAT_LILY_PAD || frame.dimension != 0 {
        return input.position;
    }

    // Off indoors (zero sky light); smoothly ramps up into open air.
    let sky = smoothstep(0.0, 0.4, input.light.y);
    if sky <= 0.0 {
        return input.position;
    }

    // Fade out before distant LOD terrain to avoid sub-pixel shimmer and keep
    // distant merged faces steady.
    let dist_sq = dot(input.position, input.position);
    if dist_sq >= 5184.0 {
        return input.position;
    }
    let fade = sky * (1.0 - smoothstep(48.0, 72.0, sqrt(dist_sq)));

    let world = input.position + frame.camera_position;
    let rain = clamp(frame.rain, 0.0, 1.0);
    let t = frame.time;

    if mat == HL_MAT_LILY_PAD {
        let p1 = world.x * 0.55 + world.z * 0.45 + t * 1.25;
        let p2 = world.x * 0.35 - world.z * 0.65 + t * 1.85;
        let bob = 0.65 * sin(p1) + 0.35 * cos(p2);
        let drift_x = 0.65 * cos(p1) + 0.35 * sin(p2);
        let drift_z = 0.65 * sin(p2) - 0.35 * cos(p1);
        let amp_y = mix(0.016, 0.028, rain) * fade;
        let amp_xz = mix(0.010, 0.018, rain) * fade;
        return input.position + vec3<f32>(drift_x * amp_xz, bob * amp_y, drift_z * amp_xz);
    }

    // Two slow incommensurate waves with fixed temporal frequencies so changes
    // in rain strength blend amplitude smoothly without phase jumps.
    let p1 = world.x * 0.45 + world.z * 0.35 + world.y * 0.20 + t * 1.45;
    let p2 = world.x * 0.85 - world.z * 0.70 + world.y * 0.35 + t * 2.35;
    let gust = mix(0.25, 0.40, rain);
    let base = 1.0 - gust;
    let wx = base * sin(p1) + gust * sin(p2);
    let wz = base * cos(p1 * 0.90 + 1.1) + gust * cos(p2 * 0.85 - 0.7);

    if mat == HL_MAT_LEAVES {
        let wy = sin(p1 * 1.15 - p2 * 0.45);
        let amp_xz = mix(0.022, 0.036, rain) * fade;
        let amp_y = mix(0.012, 0.020, rain) * fade;
        return input.position + vec3<f32>(wx * amp_xz, wy * amp_y, wz * amp_xz);
    }

    if mat == HL_MAT_VINES {
        // Wall-mounted vines sit 0.05 blocks (0.8/16) off the backing block, so
        // horizontal travel stays strictly below 0.05 blocks even in full rain.
        let wy = sin(p1 * 1.10 + 0.5);
        let amp_xz = mix(0.016, 0.026, rain) * fade;
        let amp_y = mix(0.008, 0.014, rain) * fade;
        return input.position + vec3<f32>(wx * amp_xz, wy * amp_y, wz * amp_xz);
    }

    // Grounded plants, flowers, crops and 2-block tall plants:
    // uv.y is 0 at the top of a sprite and 1 at the bottom.
    let top_weight = clamp(1.0 - input.uv.y, 0.0, 1.0);
    var weight = top_weight;
    if mat == HL_MAT_TALL_BOTTOM {
        weight = 0.55 * top_weight;
    } else if mat == HL_MAT_TALL_TOP {
        weight = mix(0.55, 1.0, top_weight);
    }
    let amp = mix(0.028, 0.042, rain) * fade * weight;
    return input.position + vec3<f32>(wx * amp, 0.0, wz * amp);
}
