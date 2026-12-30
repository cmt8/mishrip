// Foil-etched: metal under the ink of the frame, as rough as very fine sand, so that it has a soft
// grey sheen without any colours. The picture in it is printed like that of a plain card.

// How much of this spot belongs to the frame. All cards of this kind have the same one.
float framed(vec2 at) {
    vec2 past = abs(at - vec2(0.0, 0.161)) - vec2(0.307, 0.226);
    return smoothstep(-0.0015, 0.0015, max(past.x, past.y));
}

// How the grains lean, up to 0.5 for each of their two sizes. They melt into each other, and lie
// askew, as rows and corners would look like the dots of a screen. `shown` is how well they can be
// seen, from 0 to 1.
vec2 sand(vec2 at, out float shown) {
    const float COARSE = 420.0;
    const float FINE = 760.0;
    // With less than two dots of the screen for each, they would flicker.
    float coarse = visible(2.0 * COARSE);
    float fine = visible(2.0 * FINE);
    vec2 here = COARSE * turned(at, 0.6);
    vec2 lean = coarse * vec2(noise(here, 11u), noise(here, 12u));
    here = FINE * turned(at, 1.9);
    lean += fine * vec2(noise(here, 13u), noise(here, 14u));
    shown = 0.5 * (coarse + fine);
    return lean - shown;
}

vec4 coating(Spot spot, vec3 printed) {
    vec3 coat = varnish(spot, 0.05 * spot.at) * lit;
    float shown;
    vec2 lean = vec2(0.10, 0.07) * spot.at + 0.75 * sand(spot.at, shown);
    // Too small to see, the grains blur into one even sheen.
    vec3 metal = 1.7 * shine(spot, lean, mix(0.42, 0.20, shown));
    // The text is painted on it in white, which no metal shows through.
    float paint = smoothstep(0.35, 0.65, min(printed.r, min(printed.g, printed.b)));
    float bare = framed(spot.at) * (1.0 - paint);
    return mix(vec4(coat, 0.95), vec4(metal * printed, 0.62), bare);
}
