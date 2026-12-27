// An art card with the artist's signature stamped on it in gold. The rest is plain card with
// a satin varnish.

// How much of this spot is signature. In Scryfall's pictures they all have one flat colour.
float stamped(vec2 at) {
    const vec3 GOLD = vec3(0.972, 0.722, 0.080);
    return 1.0 - smoothstep(0.12, 0.30, distance(to_stored(ink(at)), GOLD));
}

vec4 coating(Spot spot, vec3 printed) {
    vec3 varnish = 0.38 * lit * shine(spot, 0.05 * spot.at, 0.20);
    float gold = stamped(spot.at);
    if (gold == 0.0) return vec4(varnish, 0.95);

    // The strokes are pressed into the card, so their edges lean.
    const vec2 STEP = vec2(0.0024, 0.0);
    vec2 slope = vec2(
        stamped(spot.at + STEP.xy) - stamped(spot.at - STEP.xy),
        stamped(spot.at + STEP.yx) - stamped(spot.at - STEP.yx)
    );
    vec2 lean = vec2(0.10, 0.07) * spot.at + 0.30 * slope;
    // A mirror has no colour of its own. Where it shows nothing bright, it is nearly black.
    vec3 mirror = 3.0 * shine(spot, lean, 0.07) + 0.9 * shine(spot, lean, 0.42);
    return mix(vec4(varnish, 0.95), vec4(mirror * vec3(1.0, 0.60, 0.15), 0.10), gold);
}
