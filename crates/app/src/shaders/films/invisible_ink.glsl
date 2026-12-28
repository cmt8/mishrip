// Invisible ink foil, on dossiers: a plain foil with a detective's notes written over the text.
// They are in dull ink of the same colour as the paper, so nobody sees them until a lamp makes
// the paper around them glare.

float darkest(vec3 printed) {
    return min(printed.r, min(printed.g, printed.b));
}

// In the pictures of these cards the notes are whiter than the paper. They are all under the art.
float written(Spot spot, vec3 printed) {
    if (spot.at.y > 0.0 || spot.at.y < -0.42) return 0.0;
    float here = darkest(printed);
    float least = here;
    float most = here;
    for (int i = 0; i < 4; i++) {
        vec2 corner = vec2(i % 2, i / 2) - 0.5;
        float near = darkest(ink(spot.at + 0.0036 * corner));
        least = min(least, near);
        most = max(most, near);
    }
    // The soft edge of a letter on top of a note is no paper either.
    float letter = 1.0 - smoothstep(0.35, 0.60, least);
    return smoothstep(0.80, 0.94, mix(here, most, letter));
}

vec4 coating(Spot spot, vec3 printed) {
    // How bright the paper is in all of the pictures.
    const float BLANK = 0.77;
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    float paper = smoothstep(0.20, 0.60, darkest(printed));
    float note = written(spot, printed);

    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    // The colours are pale on the paper, and the same on the notes.
    vec3 clear = (0.01 + 0.99 * pow(printed, vec3(0.85))) * (1.0 - 0.45 * paper);
    vec3 colours = 0.95 * iris(spot, lean, 0.9, 0.0);
    vec3 light = mix(vec3(dot(colours, vec3(0.33))), colours, 0.75) * clear;
    // The paper glares in a wide haze, in which letters turn pale and notes look like pencil.
    float haze = mix(0.03 + 0.12 * smoothstep(0.02, 0.12, -spot.at.y), 1.0, paper);
    vec3 glare = 0.6 * shine(spot, lean, 0.10) * clear + 0.8 * varnish(spot, lean)
        + 2.6 * shine(spot, lean, 0.34) * haze;
    light += glare * (1.0 - note * paper);
    float dazzled = 1.0 - exp(-dot(glare, vec3(0.5)));

    float keeps = 1.0 - 0.32 * smoothstep(0.05, 0.8, bright);
    float hidden = BLANK / max(bright, BLANK) * (1.0 - 0.34 * dazzled);
    return vec4(light, keeps * mix(1.0, hidden, note));
}
