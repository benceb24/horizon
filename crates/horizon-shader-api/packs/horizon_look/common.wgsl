fn hl_overworld_air() -> bool {
    return frame.dimension == 0 && frame.eye_in == 0u &&
        frame.blindness == 0.0 && frame.darkness == 0.0;
}

fn hl_atmosphere(direction: vec3<f32>) -> vec3<f32> {
    let sun_height = frame.sun_direction.y;
    let daylight = smoothstep(-0.20, 0.16, sun_height);
    let elevation = smoothstep(0.0, 0.85, max(direction.y, 0.0));
    let horizon = mix(vec3(0.008, 0.013, 0.031), vec3(0.54, 0.72, 0.92), daylight);
    let zenith = mix(vec3(0.0015, 0.003, 0.010), vec3(0.10, 0.32, 0.77), daylight);
    let moonlight = 1.0 - smoothstep(-0.45, -0.30, sun_height);
    let light = select(frame.sun_direction, frame.moon_direction, sun_height < -0.30);
    let toward_light = max(dot(direction, light), 0.0);
    let twilight = 1.0 - smoothstep(0.04, 0.30, abs(sun_height));
    let band = (1.0 - smoothstep(0.0, 0.25, abs(direction.y))) * toward_light;
    let light_squared = toward_light * toward_light;
    let light_fourth = light_squared * light_squared;
    let light_eighth = light_fourth * light_fourth;
    let glow = light_eighth * light_eighth;
    let sky = mix(mix(horizon, zenith, elevation), vec3(0.88, 0.21, 0.055), 0.7 * twilight * band) +
        (vec3(0.72, 0.24, 0.07) * twilight + vec3(0.16, 0.12, 0.07) * daylight +
            vec3(0.018, 0.024, 0.046) * moonlight) * glow;
    return mix(sky, frame.fog_color, frame.rain);
}

fn hl_fog(color: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    let vanilla = vanilla_fog(position);
    if !hl_overworld_air() {
        let gamma = vec3(1.0 / 2.2);
        return pow(mix(pow(color, gamma), pow(frame.fog_color, gamma), vanilla), vec3(2.2));
    }

    let distance = length(position);
    let ray = position / max(distance, 0.0001);
    let height = frame.camera_position.y + 0.5 * position.y;
    let density = mix(0.23, 0.07, smoothstep(55.0, 155.0, height));
    let range = max(frame.render_distance, 1.0);
    let haze = density * smoothstep(0.0, range, distance);
    return mix(color, hl_atmosphere(ray), max(vanilla, haze));
}
