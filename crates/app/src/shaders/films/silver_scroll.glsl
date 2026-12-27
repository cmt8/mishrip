// Silver scroll foil: smooth brushed silver under the ink. Unlike all the others, it does not
// split light into colours.

vec4 coating(Spot spot, vec3 printed) {
    vec2 lean = vec2(0.12, 0.08) * spot.at + 0.05 * grain(spot.at, 420.0);
    vec3 silver = 1.9 * shine(spot, lean, 0.24) + 2.2 * shine(spot, lean, 0.08);
    silver *= vec3(1.0, 0.98, 0.94);
    // Where little ink is on it, as in the text box, there is hardly more than bare metal. Away
    // from the light that gets nearly black.
    float bare = smoothstep(0.25, 0.75, min(printed.r, min(printed.g, printed.b)));
    vec3 light = silver * (0.02 + 0.98 * printed);
    return vec4(light, mix(0.72, 0.26, bare));
}
