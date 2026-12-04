fn material(input: MaterialInput) -> Surface {
    let lit = hl_light(input.albedo.rgb * input.lit_tint);
    let surface = hl_water(input, vec4(lit, input.albedo.a));
    return Surface(vec4(hl_fog(surface.rgb, input.position), surface.a));
}
