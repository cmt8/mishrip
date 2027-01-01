// A layer of clear varnish stands proud of the rainbow film. The relief
// comes from the printing under the lamp, so it moves with that artwork.
float relief_height(vec2 at) {
    vec3 c = ink(at);
    float bright = max(c.r, max(c.g, c.b));
    float chroma = bright - min(c.r, min(c.g, c.b));
#ifdef VAULT_FRAME
    // The vault's metallic rails curl around the two ends of the title
    // and the rules panel. Leave the pale paper in those panels matte.
    vec2 p = vec2(abs(at.x), at.y);
    float title = outside(p - vec2(0.0, 0.424), vec2(0.314, 0.027), 0.020);
    float rules = outside(p + vec2(0.0, 0.240), vec2(0.307, 0.178), 0.012);
    float rail = min(title, rules);
    float paper = smoothstep(-0.003, 0.002, rail);
    float trim = 1.0 - smoothstep(0.006, 0.019, rail);
    trim = max(trim, smoothstep(0.377, 0.405, p.y));
    trim = max(trim, smoothstep(0.289, 0.325, p.x) * (1.0 - smoothstep(-0.021, 0.044, p.y)));
    // The brightest details in the artwork get a thinner coat than the rails.
    float raised = mix(0.64 * smoothstep(0.10, 0.78, bright + 0.4 * chroma),
                       0.50 + 0.50 * smoothstep(0.02, 0.5, bright), trim);
    return paper * raised * smoothstep(-0.430, -0.418, at.y) * (1.0 - smoothstep(0.478, 0.490, at.y));
#else
    return smoothstep(0.05, 0.42, chroma + 0.15 * bright) * smoothstep(-0.39, 0.0, at.y);
#endif
}

vec4 coating(Spot spot, vec3 printed) {
    const vec2 STEP = vec2(0.0022, 0.0);
    vec2 at = spot.at;
    float depth = relief_height(at);
    vec2 slope = vec2(relief_height(at + STEP.xy) - relief_height(at - STEP.xy),
                      relief_height(at + STEP.yx) - relief_height(at - STEP.yx));
    vec2 base = vec2(0.07, 0.04) * at;
    vec2 lean = base - 0.24 * visible(350.0) * slope;
    lean += 0.012 * visible(200.0) * noise_slope(at * 99.0, 12u);
    vec3 glass = shine(spot, lean, 0.043);
    vec3 colour = iris(spot, base, 1.12, 0.6) * through(printed);
    vec3 light = (0.35 + 1.7 * depth) * colour + 0.7 * varnish(spot, base);
    light += depth * glass * (0.75 + 1.9 * dot(glass, vec3(0.33)));
    return vec4(light, 1.0 - 0.21 * depth);
}
