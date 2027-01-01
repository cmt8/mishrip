// Textured foil. The relief follows the ink on this printing. In particular
// the diagonal lines on the Breaking News sheet run across the whole picture.
float density(vec2 at) {
    return dot(ink(at), vec3(0.30, 0.55, 0.15));
}

vec4 coating(Spot spot, vec3 printed) {
    vec2 at = spot.at;
    const vec2 STEP = vec2(0.0016, 0.0);
    vec2 bevel = vec2(density(at + STEP.xy) - density(at - STEP.xy),
                      density(at + STEP.yx) - density(at - STEP.yx));
    vec2 lean = vec2(0.07, 0.04) * at;
    float relief = smoothstep(-0.433, -0.410, at.y);
    // Fade out the weave before its lines become closer than two screen pixels.
    float weave = smoothstep(290.0, 680.0, height / dot_size);
#ifdef BREAKING_NEWS
    // The newsprint has one strong diagonal and a much fainter crossing thread.
    const vec2 across = vec2(0.7071, -0.7071);
    vec2 thread = vec2(dot(at, across), dot(at, vec2(-across.y, across.x)));
    vec2 ribs = sin(6.2832 * vec2(196.0, 177.0) * thread);
    vec2 press = 0.040 * ribs.x * across + 0.011 * ribs.y * vec2(-across.y, across.x);
    float box = outside(at - vec2(0.0, -0.240), vec2(0.307, 0.183), 0.012);
    float name = outside(at - vec2(0.0, 0.426), vec2(0.314, 0.030), 0.020);
    relief *= mix(0.25, 1.0, smoothstep(-0.003, 0.002, min(box, name)));
#else
    vec2 press = 0.020 * sin(6.2832 * vec2(162.0, 168.0) * at);
#endif
    vec2 broad = lean + 0.035 * noise_slope(10.0 * at, 17u);
    lean += relief * (0.22 * visible(380.0) * bevel + weave * press + 0.020 * grain(at, 460.0));
    // The rainbow lies below the varnish. Its larger bands remain visible
    // through the satin glints on the crests of the pressed lines.
    vec3 colour = iris(spot, broad, 1.06, 0.45);
    vec3 satin = shine(spot, lean, 0.12);
    float high = relief * min(1.0, 2.5 * length(bevel));
    vec3 light = colour * through(printed) * (0.38 + 1.35 * relief);
    light += satin * (0.12 + 0.52 * high) + 0.35 * varnish(spot, lean);
    return vec4(light, 1.0 - 0.27 * relief);
}
