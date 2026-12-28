// Foil-etched: metal under the ink of the frame, roughened into fine grains that sparkle one by
// one, without any colours. The picture in it is printed like that of a plain card.

// How much of this spot belongs to the frame. All cards of this kind have the same one.
float framed(vec2 at) {
    vec2 past = abs(at - vec2(0.0, 0.161)) - vec2(0.307, 0.226);
    return smoothstep(-0.0015, 0.0015, max(past.x, past.y));
}

vec4 coating(Spot spot, vec3 printed) {
    const float GRAINS = 300.0;
    vec3 coat = varnish(spot, 0.05 * spot.at) * lit;
    vec2 lean = vec2(0.10, 0.07) * spot.at + 0.55 * grain(spot.at, GRAINS);
    // Too small to see, the grains blur into one soft sheen.
    vec3 metal = 1.7 * shine(spot, lean, mix(0.42, 0.13, visible(GRAINS)));
    // The text is painted on it in white, which no metal shows through.
    float paint = smoothstep(0.35, 0.65, min(printed.r, min(printed.g, printed.b)));
    float bare = framed(spot.at) * (1.0 - paint);
    return mix(vec4(coat, 0.95), vec4(metal * printed, 0.62), bare);
}
