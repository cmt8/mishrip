// A line drawing with its frame, the artist's signature and a sketch of his stamped on it in
// gold. It is sold as foil, but the rest is plain card with a satin varnish.

// How much of this spot is gold. That is the only strong yellow, as the drawing is a sepia.
float stamped(vec2 at) {
    vec3 colour = to_stored(ink(at));
    float yellow = (colour.g - colour.b) / (colour.r + 0.12);
    // Scryfall's pictures have a reflection in the gold, where it is pale.
    return smoothstep(0.13, 0.25, yellow + 0.1 * smoothstep(0.7, 0.9, colour.r));
}

vec4 coating(Spot spot, vec3 printed) {
    // The window with the drawing has the same height on all of these cards.
    float drawing = 1.0 - smoothstep(0.211, 0.213, abs(spot.at.y - 0.159));
    float gold = stamped(spot.at) * (1.0 - drawing);
    // The outline of the turtle in it is stamped in silver. It is the coolest of the light inks.
    vec3 stored = to_stored(printed);
    float cool = 1.0 - smoothstep(0.03, 0.07, stored.r - stored.b);
    float silver = 0.7 * smoothstep(0.55, 0.8, stored.b) * cool * drawing;

    // What is stamped gets pressed into the card, so its edges lean.
    const vec2 STEP = vec2(0.0018, 0.0);
    vec2 slope = vec2(
        stamped(spot.at + STEP.xy) - stamped(spot.at - STEP.xy),
        stamped(spot.at + STEP.yx) - stamped(spot.at - STEP.yx)
    );
    vec2 lean = vec2(0.10, 0.07) * spot.at + 0.2 * slope + 0.05 * grain(spot.at, 420.0);
    // A mirror has no colour of its own. Where it shows nothing bright, it is nearly black.
    vec3 mirror = 3.4 * shine(spot, lean, 0.18) + 0.3 * shine(spot, lean, 0.42);

    vec3 coat = 1.6 * varnish(spot, 0.05 * spot.at) * lit + silver * mirror;
    return mix(vec4(coat, 0.95), vec4(mirror * vec3(1.0, 0.62, 0.07), 0.10), gold);
}
