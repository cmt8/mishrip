// Traditional foil: a perfectly smooth film. Each lamp shows as one wide rainbow in it, all
// the way across the card. This is what commons have, so the print leads and the foil only
// tints it.

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 light = 0.95 * iris(spot, lean, 0.9, 0.7);
    light = mix(vec3(dot(light, vec3(0.33))), light, 0.75);
    // Light ink lets all of it through, black next to nothing.
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    light *= 0.004 + 0.996 * pow(printed, vec3(0.85));
    light += 0.8 * varnish(spot, lean);
    return vec4(light, 1.0 - 0.32 * smoothstep(0.05, 0.8, bright));
}
