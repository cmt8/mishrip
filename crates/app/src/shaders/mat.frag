// The cutting mat that everything lies on: matt green plastic, ruled in squares, with the
// marks of all the packs that were cut open on it.

in vec2 v_mat;
out vec4 result;

const float SQUARE = 34.0; // points
const float FIVE = 5.0 * SQUARE;

// How much of a pixel a line covers that is so far away. Fine lines get faint, not thinner.
float line(float away, float width) {
    float fine = max(width, dot_size);
    return clamp(0.5 + (0.5 * fine - abs(away)) / dot_size, 0.0, 1.0) * min(width / dot_size, 1.0);
}

float to_line(float at, float step) {
    return abs(fract(at / step + 0.5) - 0.5) * step;
}

// A few straight cuts. Negative where the light falls into one, positive on the far side of it.
float cuts(vec2 at) {
    // Large squares hold one at most, which stays inside, so only this one is worth a look.
    const float LARGE = 400.0;
    vec2 cell = floor(at / LARGE);
    if (random(cell, 21u) > 0.6) return 0.0;
    vec2 way = at - (cell + 0.3 + 0.4 * random2(cell, 22u)) * LARGE;
    float angle = 3.14159 * random(cell, 24u);
    vec2 along = vec2(cos(angle), sin(angle));
    float run = dot(way, along) / (LARGE * mix(0.10, 0.30, random(cell, 25u)));
    float away = dot(way, vec2(-along.y, along.x));
    float deep = max(1.0 - run * run, 0.0) * mix(0.4, 1.0, random(cell, 26u));
    return deep * (line(away - 0.5, 0.8) - 0.8 * line(away + 0.6, 0.9));
}

void main() {
    vec2 at = v_mat;
    vec3 place = vec3(at / window.y, 0.0);

    // A pool of light under the lamp, a little towards the middle, where the player looks.
    vec2 off = place.xy - 0.36 * MAIN_LAMP.xy;
    float reach = dot(off, off) / (0.55 + 0.25 * window.x / window.y);
    float bright = exp(-1.9 * reach);
    vec3 colour = mix(to_light(dark.rgb), to_light(lit.rgb), bright);

    // Plastic with a grain, and years of use.
    float grain = random(at / max(1.0, dot_size), 1u) - 0.5;
    float worn = noise(at / 90.0, 3u) * 0.6 + noise(at / 23.0, 4u) * 0.4;
    colour *= 1.0 + 0.09 * grain + 0.16 * (worn - 0.5);

    float ruled = max(line(to_line(at.x, SQUARE), 0.8), line(to_line(at.y, SQUARE), 0.8));
    float bold = max(line(to_line(at.x, FIVE), 1.3), line(to_line(at.y, FIVE), 1.3));
    float printed = max(0.055 * ruled, 0.16 * bold) * (0.55 + 0.75 * worn);
    colour = mix(colour, to_light(ink.rgb), printed * (0.35 + 0.65 * bright));

    colour *= 1.0 + 0.35 * cuts(at);

    // The lamps show on it as a faint, wide sheen.
    vec3 to_eye = normalize(vec3(0.0, 0.0, EYE) - place);
    vec3 facing = normalize(vec3(0.05 * grain, 0.05 * (worn - 0.5), 1.0));
    vec3 mirrored = reflect(-to_eye, facing);
    for (int i = 0; i < LAMPS; i++) {
        if (is_off(i, hand)) break;
        Lamp lamp = lamp(i, hand);
        vec3 way = lamp.at - place;
        float away = length(mirrored - normalize(way)) / 0.42;
        colour += 0.009 * lamp.colour * exp(-away * away);
    }
    result = vec4(to_stored(colour) + grain / 255.0, 1.0);
}
