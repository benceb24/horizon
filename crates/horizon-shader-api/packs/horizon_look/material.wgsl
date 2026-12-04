fn material(input: MaterialInput) -> Surface {
    let lit = hl_light(input.albedo.rgb * input.lit_tint, input.albedo.rgb * input.shaded_tint.rgb,
        input.position, input.normal, input.light, input.screen, input.emission,
        input.material == 10u);
    let surface = hl_water(input, vec4(lit, input.albedo.a));
    return Surface(vec4(hl_fog(surface.rgb, input.position), surface.a));
}
