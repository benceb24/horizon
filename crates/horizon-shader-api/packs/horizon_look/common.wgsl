fn hl_overworld_air() -> bool {
    return frame.dimension == 0 && frame.eye_in == 0u &&
        frame.blindness == 0.0 && frame.darkness == 0.0;
}

// How much of the sky is lit by day, 0 at night, from the sun's height.
fn hl_daylight() -> f32 {
    return smoothstep(-0.28, 0.12, frame.sun_direction.y);
}

// 1 while the sun is near the horizon (dawn and dusk), 0 at noon and midnight.
fn hl_twilight() -> f32 {
    return 1.0 - smoothstep(0.05, 0.35, abs(frame.sun_direction.y));
}

fn hl_atmosphere(direction: vec3<f32>) -> vec3<f32> {
    let sun_height = frame.sun_direction.y;
    let daylight = hl_daylight();
    let up = max(direction.y, 0.0);
    let elevation = smoothstep(0.0, 0.85, up);
    let low = 1.0 - smoothstep(0.0, 0.45, up);
    let horizon = mix(HL_NIGHT_HORIZON, HL_DAY_HORIZON, daylight);
    let zenith = mix(HL_NIGHT_ZENITH, HL_DAY_ZENITH, daylight);
    var sky = mix(horizon, zenith, elevation);

    // Dawn and dusk tint the whole sky, warmest low and toward the sun.
    let twilight = hl_twilight();
    let toward_sun = max(dot(direction, frame.sun_direction), 0.0);
    let dusk = mix(HL_DUSK_ZENITH, HL_DUSK_HORIZON, low) +
        HL_DUSK_SUN * (low * toward_sun * toward_sun);
    sky = mix(sky, dusk, twilight);

    let moonlight = 1.0 - smoothstep(-0.45, -0.30, sun_height);
    let light = select(frame.sun_direction, frame.moon_direction, sun_height < -0.30);
    let toward_light = max(dot(direction, light), 0.0);
    let light_squared = toward_light * toward_light;
    let light_fourth = light_squared * light_squared;
    let light_eighth = light_fourth * light_fourth;
    let glow = light_eighth * light_eighth;
    sky += (HL_DUSK_GLOW * twilight + HL_SUN_GLOW * daylight + HL_MOON_GLOW * moonlight) * glow;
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
    let density = mix(HL_HAZE_LOW, HL_HAZE_HIGH, smoothstep(55.0, 155.0, height));
    let range = max(frame.render_distance, 1.0);
    // Clear near the camera, thickening over the far half of the view.
    let haze = density * smoothstep(HL_HAZE_START * range, range, distance);
    return mix(color, hl_atmosphere(ray), max(vanilla, haze));
}
