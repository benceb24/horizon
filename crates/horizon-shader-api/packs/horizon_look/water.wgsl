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

fn hl_water(input: MaterialInput, color: vec4<f32>) -> vec4<f32> {
    if input.fluid != 1u || !input.translucent || !hl_overworld_air() {
        return color;
    }

    let distance = length(input.position);
    let view = input.position / max(distance, 0.0001);
    let world = input.position + frame.camera_position;
    let near = 1.0 - smoothstep(24.0, 96.0, distance);
    // Two scrolling bands of interference noise, anchored to the world.
    let a = world.xz * 1.4 + frame.time * vec2(0.51, -0.33);
    let b = world.xz * 3.2 + frame.time * vec2(-0.74, 0.42);
    let slope = vec2(sin(a.x + sin(a.y)), cos(a.y + cos(a.x))) * 0.085 +
        vec2(cos(b.y - sin(b.x)), sin(b.x + cos(b.y))) * 0.035 *
            (1.0 - smoothstep(12.0, 36.0, distance));
    let normal = normalize(input.normal + vec3(slope.x, 0.0, slope.y) * near);
    let reflected = reflect(view, normal);
    let grazing = 1.0 - clamp(dot(-view, normal), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * grazing * grazing * grazing * grazing * grazing;
    let sky_light = smoothstep(0.30, 0.95, input.light.y);
    var reflection = hl_atmosphere(reflected) * sky_light;
    let position = frame.view * vec4(input.position, 1.0);
    if water_reflections && near > 0.0 && fresnel > 0.035 {
        reflection = mix(reflection, hl_water_reflection(position, reflected, reflection), near);
    }

    let size = vec2<f32>(textureDimensions(opaque_depth));
    let pixel = vec2<i32>(clamp(input.screen * size, vec2(0.0), size - 1.0));
    let depth = textureLoad(opaque_depth, pixel, 0);
    let thickness = select(8.0, max(hl_water_depth(input.screen, depth) + position.z, 0.0), depth > 0.0);
    let absorption = 1.0 - exp(-0.34 * thickness);
    let water = color.rgb * mix(1.0, 0.42, absorption);
    let opacity = mix(0.23, 0.83, absorption);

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
