// Neon ink foil: fluorescent ink printed on top of an ordinary foil card. It is perfectly matt
// and seems to glow, so where the foil turns white under a lamp, the ink keeps its colour.

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec4 foil = traditional(spot, lean, printed);

    // All of these cards have a neon line at this point, which tells the colour of the ink.
    const vec2 LINE = vec2(0.2537, -0.3926);
    vec2 sample_at = vec2(LINE.x / ASPECT + 0.5, 0.5 - LINE.y);
    vec3 neon = textureLod(picture, sample_at, 0.0).rgb;
    float inked = 1.0 - smoothstep(0.04, 0.09, distance(to_stored(printed), neon));
    // It gives back more light than falls on it, but only in its own colour.
    return mix(foil, vec4(0.8 * printed, 0.95), inked);
}
