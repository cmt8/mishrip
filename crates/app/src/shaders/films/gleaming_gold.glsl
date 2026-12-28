// Gleaming gold: flakes of gold leaf on the stone frame round Smaug the Magnificent, and all
// over the banners. The stone between them and the picture in the middle are plain card.

// How much of this spot is gold: all that is light and yellow outside of the picture.
float gilded(vec2 at) {
    vec2 window = abs(at - vec2(0.0086, -0.020)) - vec2(0.2533, 0.2687);
    vec3 colour = to_stored(ink(at));
    float yellow = (2.0 * colour.g - colour.r - colour.b) / (colour.r + 0.12);
    // The dragon's breath is greener than any gold.
    yellow = smoothstep(0.04, 0.12, yellow) * smoothstep(-0.02, 0.02, colour.r - colour.g);
    // Where the picture shows the gold in bright light, it is nearly white.
    yellow = max(yellow, smoothstep(0.78, 0.88, colour.r));
    return yellow * smoothstep(0.32, 0.55, colour.r) * step(0.0, max(window.x, window.y));
}

vec4 coating(Spot spot, vec3 printed) {
    vec3 coat = varnish(spot, 0.05 * spot.at) * lit;
    float gold = gilded(spot.at);
    if (gold == 0.0) return vec4(coat, 0.95);

    // Leaf is never quite smooth, and a flake falls off towards its edges.
    const vec2 STEP = vec2(0.0018, 0.0);
    vec2 slope = vec2(
        gilded(spot.at + STEP.xy) - gilded(spot.at - STEP.xy),
        gilded(spot.at + STEP.yx) - gilded(spot.at - STEP.yx)
    );
    vec2 lean = vec2(0.10, 0.07) * spot.at + 0.12 * slope;
    lean += 0.05 * visible(120.0) * noise_slope(60.0 * spot.at, 1u);
    vec3 mirror = 2.8 * shine(spot, lean, 0.16) + 0.3 * shine(spot, lean, 0.42);
    // Where it mirrors nothing bright, the dark letters on it would get lost. So it keeps a bit
    // more of its colour than real gold.
    vec4 metal = vec4(mirror * vec3(1.0, 0.68, 0.20), 0.25);
    // The real card has hardly any behind the line with the artist.
    float dull = 1.0 - smoothstep(0.026, 0.036, abs(spot.at.y + 0.453));
    metal = mix(metal, vec4(0.1 * metal.rgb, 0.85), dull);
    return mix(vec4(coat, 0.95), metal, gold);
}
