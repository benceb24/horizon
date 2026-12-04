fn entity(input: EntityInput) -> Surface {
    let base = input.albedo.rgb * input.tint.rgb * input.shade;
    let gamma = vec3(1.0 / 2.2);
    let flashed = pow(mix(pow(base, gamma), pow(input.overlay.rgb, gamma), input.overlay.a), vec3(2.2));
    let lit = hl_light(flashed * input.lightmap, flashed, input.position, input.normal, input.light,
        input.screen, 0.0, false);
    return Surface(vec4(hl_fog(lit, input.position), input.albedo.a * input.tint.a));
}
