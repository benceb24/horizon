override water_reflections: bool = false;

fn hl_water_depth(uv: vec2<f32>, depth: f32) -> f32 {
    let clip = vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0) - frame.jitter, depth, 1.0);
    let view = frame.projection_inverse * clip;
    return -view.z / max(view.w, 0.000001);
}

fn hl_water_reflection(position: vec4<f32>, direction: vec3<f32>, sky: vec3<f32>) -> vec3<f32> {
    let ray = frame.view * vec4(direction, 0.0);
    let size = vec2<f32>(textureDimensions(opaque_depth));
    var last_gap = -1.0;
    for (var i = 1u; i <= 10u; i += 1u) {
        let travel = 0.12 * f32(i * i);
        let sample_pos = position + ray * travel;
        let clip = frame.projection * sample_pos;
        if clip.w <= 0.0 { break; }
        let uv = (clip.xy / clip.w + frame.jitter) * vec2(0.5, -0.5) + 0.5;
        let edge = min(uv, 1.0 - uv);
        let margin = min(edge.x, edge.y);
        if margin <= 0.0 { break; }

        let pixel = vec2<i32>(uv * size);
        let depth = textureLoad(opaque_depth, pixel, 0);
        let gap = -sample_pos.z - hl_water_depth(uv, depth);
        if gap >= 0.0 && last_gap < 0.0 {
            let terrain = textureLoad(opaque_color, pixel, 0).rgb;
            let weight = smoothstep(0.0, 0.08, margin) *
                (1.0 - smoothstep(0.15, 0.85, gap)) *
                (1.0 - smoothstep(6.0, 12.0, travel));
            return mix(sky, terrain, weight * step(0.00001, depth) *
                step(0.00001, max(terrain.r, max(terrain.g, terrain.b))));
        }
        last_gap = gap;
    }
    return sky;
}

// A hash of a lattice point, 0..1: the PCG permutation (Jarzynski and Olano, "Hash Functions
// for GPU Rendering", JCGT 2020) of the point's two integers, the same on every GPU.
fn hl_water_hash(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(vec2<i32>(p));
    var h = q.x * 747796405u + q.y * 2891336453u + 2654435769u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

// The gradient of smooth value noise at `p`.
fn hl_water_gradient(p: vec2<f32>) -> vec2<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hl_water_hash(i);
    let b = hl_water_hash(i + vec2(1.0, 0.0));
    let c = hl_water_hash(i + vec2(0.0, 1.0));
    let d = hl_water_hash(i + vec2(1.0, 1.0));
    let k = a - b - c + d;
    return du * vec2(b - a + k * u.y, c - a + k * u.x);
}

// The water surface's slope at a world point: three octaves of value noise, each turned and
// drifting its own way, so the waves never line up into rows. Finer octaves fade with distance.
fn hl_water_slope(xz: vec2<f32>, distance: f32) -> vec2<f32> {
    let t = frame.time;
    let fine = 1.0 - smoothstep(10.0, 40.0, distance);
    var slope = hl_water_gradient(xz * 0.55 + t * vec2(0.21, 0.13)) * 0.55;
    let r1 = mat2x2<f32>(0.80, 0.60, -0.60, 0.80);
    slope += r1 * hl_water_gradient((r1 * xz) * 1.35 + t * vec2(-0.35, 0.27)) * 0.30;
    let r2 = mat2x2<f32>(0.28, -0.96, 0.96, 0.28);
    slope += r2 * hl_water_gradient((r2 * xz) * 3.10 + t * vec2(0.52, 0.47)) * 0.16 * fine;
    return slope;
}

fn hl_water(input: MaterialInput, color: vec4<f32>) -> vec4<f32> {
    if input.fluid != 1u || !input.translucent || !hl_overworld_air() {
        return color;
    }

    let distance = length(input.position);
    let view = input.position / max(distance, 0.0001);
    let world = input.position + frame.camera_position;
    let near = 1.0 - smoothstep(24.0, 96.0, distance);
    let slope = hl_water_slope(world.xz, distance) * HL_WAVE_STRENGTH;
    let normal = normalize(input.normal + vec3(slope.x, 0.0, slope.y) * near);
    let reflected = reflect(view, normal);
    let grazing = 1.0 - clamp(dot(-view, normal), 0.0, 1.0);
    let grazing_fifth = grazing * grazing * grazing * grazing * grazing;
    let fresnel = HL_WATER_REFLECT + (1.0 - HL_WATER_REFLECT) * grazing_fifth;
    let sky_light = smoothstep(0.30, 0.95, input.light.y);
    var reflection = hl_atmosphere(reflected) * sky_light;
    let position = frame.view * vec4(input.position, 1.0);
    if water_reflections && near > 0.0 && fresnel > HL_WATER_REFLECT + 0.015 {
        reflection = mix(reflection, hl_water_reflection(position, reflected, reflection), near);
    }

    let size = vec2<f32>(textureDimensions(opaque_depth));
    let pixel = vec2<i32>(clamp(input.screen * size, vec2(0.0), size - 1.0));
    let depth = textureLoad(opaque_depth, pixel, 0);
    let measured = select(HL_WATER_FAR_DEPTH, max(hl_water_depth(input.screen, depth) + position.z, 0.0),
        depth > 0.0);
    // Far water takes one depth before the render distance, so the near water's last chunks and
    // the far terrain's water (whose bed may be coarse or missing) meet without an edge.
    let range = max(frame.render_distance, 1.0);
    let thickness = mix(measured, HL_WATER_FAR_DEPTH, smoothstep(0.45 * range, 0.85 * range, distance));
    let absorption = 1.0 - exp(-HL_WATER_ABSORPTION * thickness);
    let water = color.rgb * mix(1.0, HL_WATER_DARKEST, absorption);
    let opacity = mix(HL_WATER_CLEAR, HL_WATER_DEEP, absorption);

    // Keep the offset subpixel at the shore and fade it out well before distant meshes.
    let refracted_uv = clamp(input.screen + slope * (13.0 * near * absorption) / size,
        vec2(0.0), 1.0 - 0.5 / size);
    let refracted_pixel = vec2<i32>(refracted_uv * size);
    let refracted_depth = textureLoad(opaque_depth, refracted_pixel, 0);
    let behind = textureLoad(opaque_color, refracted_pixel, 0).rgb;
    let refraction = 0.18 * near * absorption *
        step(-position.z, hl_water_depth(refracted_uv, refracted_depth)) *
        step(0.00001, max(behind.r, max(behind.g, behind.b)));
    let body = mix(water, behind, refraction);
    let coat = fresnel * mix(0.35, 1.0, sky_light);
    let alpha = mix(opacity, 1.0, coat);
    return vec4(mix(body, reflection, coat / alpha), alpha);
}
