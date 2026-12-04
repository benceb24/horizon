// Reinhard luminance curve adapted from Bevy 0.18.1, MIT OR Apache-2.0.
// Bevy credits https://64.github.io/tonemapping/ for Reinhard.

override hl_exposure: f32 = 0.15;
override hl_contrast: f32 = 1.05;
override hl_saturation: f32 = 1.05;
override hl_warmth: f32 = 0.05;

fn tonemap(input: TonemapInput) -> vec3<f32> {
    if !hl_overworld_air() {
        return input.color;
    }

    // Cancel the luminance division in Reinhard to keep black finite.
    let luminance = dot(input.color, frame.luminance);
    let mapped = input.color / (1.0 + luminance / frame.headroom);
    let exposed = mapped * exp2(hl_exposure);
    let contrasted = vec3(0.18) + (exposed - vec3(0.18)) * hl_contrast;
    let gray = dot(contrasted, frame.luminance);
    let graded = mix(vec3(gray), contrasted, hl_saturation) *
        vec3(1.0 + hl_warmth, 1.0, 1.0 - hl_warmth);
    return max(graded, vec3(0.0));
}
