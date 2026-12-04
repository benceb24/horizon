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
    let toward_sun = max(dot(direction, frame.sun_direction), 0.0);
    let twilight = 1.0 - smoothstep(0.04, 0.30, abs(sun_height));
    let band = (1.0 - smoothstep(0.0, 0.25, abs(direction.y))) * toward_sun;
    let glow = pow(toward_sun, 16.0);
    let sky = mix(horizon, zenith, elevation) +
        vec3(0.95, 0.24, 0.045) * twilight * (0.48 * band + 0.40 * glow) +
        vec3(0.16, 0.12, 0.07) * daylight * glow;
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
