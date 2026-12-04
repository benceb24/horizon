override hl_exposure: f32 = 0.6;
override hl_contrast: f32 = 1.0;
override hl_saturation: f32 = 1.1;
override hl_warmth: f32 = 0.0;

// Straight up to a knee, then an exponential shoulder that reaches `white` (the display's
// headroom) only at infinity: mid tones keep vanilla's brightness, highlights roll off.
fn hl_curve(l: f32, white: f32) -> f32 {
    let knee = HL_TONE_KNEE * white;
    let room = white - knee;
    return knee + room * (1.0 - exp(-(l - knee) / room));
}

fn tonemap(input: TonemapInput) -> vec3<f32> {
    if !hl_overworld_air() {
        return input.color;
    }

    let exposed = max(input.color, vec3(0.0)) * exp2(hl_exposure);
    // On luminance, so hues stay; below the knee the colour is left as it is (and black finite).
    let luminance = dot(exposed, frame.luminance);
    let knee = HL_TONE_KNEE * frame.headroom;
    let scale = select(hl_curve(luminance, frame.headroom) / max(luminance, knee), 1.0, luminance <= knee);
    let mapped = exposed * scale;
    let contrasted = vec3(0.18) + (mapped - vec3(0.18)) * hl_contrast;
    let gray = dot(contrasted, frame.luminance);
    let graded = mix(vec3(gray), contrasted, hl_saturation) *
        vec3(1.0 + hl_warmth, 1.0, 1.0 - hl_warmth);
    return max(graded, vec3(0.0));
}
