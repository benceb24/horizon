fn sky(input: SkyInput) -> vec4<f32> {
    if !hl_overworld_air() {
        return input.color;
    }
    return vec4(hl_atmosphere(input.direction), input.color.a);
}
