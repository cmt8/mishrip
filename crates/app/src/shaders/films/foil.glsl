// Traditional foil: a perfectly smooth film. Each lamp shows as one wide rainbow in it, all
// the way across the card.

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 light = 1.9 * iris(spot, lean, 0.95, 1.0);
    // Light ink lets all of it through, black next to nothing.
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    light *= 0.015 + 0.985 * pow(printed, vec3(0.7));
    light += 0.14 * shine(spot, lean, 0.10);
    return vec4(light, 1.0 - 0.55 * smoothstep(0.05, 0.8, bright));
}
