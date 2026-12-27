// Halo foil: ribbons of fine lines, folded like the colours on marbled paper.

struct Layer {
    float depth; // the same all along a line
    vec2 slope;  // how steeply it rises
};

// Straight layers that were pushed to and fro in a few directions. This stretches and folds
// them, but they never cross and never close to a ring.
Layer marble(vec2 at) {
    const float WAVES = 4.4;
    const float REACH = 0.25;
    // Where a small step to the right or up on the card leads among the straight layers.
    vec2 to_right = vec2(1.0, 0.0);
    vec2 to_up = vec2(0.0, 1.0);
    for (int i = 0; i < 4; i++) {
        vec2 draw = random2(vec2(i, seed), 61u);
        float angle = 2.4 * float(i) + 1.5 * draw.x;
        vec2 push = vec2(cos(angle), sin(angle));
        vec2 across = vec2(-push.y, push.x);
        float phase = WAVES * dot(at, across) + 6.2832 * draw.y;
        float shear = REACH * WAVES * cos(phase);
        at += REACH * sin(phase) * push;
        to_right += shear * dot(to_right, across) * push;
        to_up += shear * dot(to_up, across) * push;
    }
    return Layer(at.y, vec2(to_right.y, to_up.y));
}

vec4 coating(Spot spot, vec3 printed) {
    const float LINES = 150.0;
    Layer layer = marble(spot.at);
    float ribbon = noise(vec2(19.0 * layer.depth, seed), 71u);
    float turned = noise(vec2(9.0 * layer.depth, seed), 73u);
    // Lines that are finer than a pixel blend into an even shine.
    float seen = visible(1.5 * LINES * length(layer.slope));
    float line = mix(0.5, noise(vec2(LINES * layer.depth, seed), 72u), seen);
    float soft = mix(0.30, 0.10, seen);
    float strength = smoothstep(0.5 - soft, 0.5 + soft, ribbon) * smoothstep(0.35, 0.65, line);

    Film film;
    film.lean = vec2(0.0);
    // The grooves of a ribbon do not quite follow it. This way neighbours have the same colour,
    // but they do not all light up at the same place.
    film.across = atan(layer.slope.y, layer.slope.x) + 0.9 * (turned - 0.5);
    // The colour also changes from one side of a ribbon to the other.
    film.spacing = 1.35 + 1.1 * (turned - 0.5) + 0.15 * line;
    film.smear = 0.26;
    film.focus = 0.05;
    film.white = 0.0;
    vec3 flash = rainbow(spot, film);
    // Some of it is not split, so that it turns to cream and white where it is strongest.
    flash += 0.12 * (flash.r + flash.g + flash.b);

    // Light passes the ink twice, on its way in and out. Dark ink is a screen of fine dots,
    // and the foil glitters between them.
    vec3 clear = through(printed);
    clear = (clear * clear + 0.015) * (1.0 + grain(spot.at, 360.0).x * (1.0 - printed));
    vec3 light = 20.0 * strength * flash * clear;
    light += 0.4 * shine(spot, 0.06 * spot.at, 0.22) * clear;
    return vec4(light, 0.74);
}
