// Traditional foil, and nothing else.

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    return traditional(spot, vec2(0.07, 0.04) * spot.at, printed);
}
