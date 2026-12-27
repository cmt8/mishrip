// Galaxy foil: a quiet film with planets, dots and star dust that flash one by one.

struct Disc {
    vec2 cell;    // different for every disc, to look up what is random about it
    vec2 at;      // from its middle, in radii
    float inside; // 1 within, 0 outside
};

// The disc that covers this point, if any. Every cell of a grid holds at most one, and
// `upto` says which share of them has the first, the second or the third of the `radii`.
Disc disc_at(vec2 at, float cells, vec3 upto, vec3 radii, uint salt) {
    Disc found = Disc(vec2(0.0), vec2(0.0), 0.0);
    float pixel = dot_size / height;
    vec2 grid = at * cells + 64.0 * seed;
    // No radius is more than half a cell, so only the four nearest cells reach here.
    vec2 home = floor(grid - 0.5);
    for (int i = 0; i < 4; i++) {
        vec2 cell = home + vec2(i & 1, i >> 1);
        float draw = random(cell, salt);
        if (draw >= upto.z) continue;
        float radius = draw < upto.x ? radii.x : draw < upto.y ? radii.y : radii.z;
        vec2 way = (grid - cell - random2(cell, salt + 1u)) / cells;
        // What is smaller than a pixel fills one, but more faintly.
        float drawn = max(radius, 0.6 * pixel);
        float inside = clamp((drawn - length(way)) / pixel + 0.5, 0.0, 1.0);
        inside *= radius * radius / (drawn * drawn);
        if (inside > found.inside) found = Disc(cell, way / radius, inside);
    }
    return found;
}

// Which share of the cells hold a planet, a big dot or a small one.
const vec3 LARGE = vec3(0.036, 0.14, 0.32);

// The colour in which a planet or a dot flashes.
vec3 flash(Spot spot, Disc disc) {
    float draw = random(disc.cell, 11u);
    Film film;
    film.focus = 0.03;
    film.white = 0.0;
    vec3 colour;
    if (draw < LARGE.x) {
        // Half violet and half warm, like a little ball that is lit from below. Fine and steep
        // grooves keep it that way over a wide range of angles.
        film.lean = vec2(0.0, 1.0);
        film.across = 1.35 + 0.45 * random(disc.cell, 23u);
        film.spacing = 0.27 * (1.0 - 0.04 * disc.at.y);
        film.smear = 0.45;
        vec3 above = rainbow(spot, film);
        film.spacing *= 1.32;
        float rise = disc.at.y + 3.0 * dot(spot.to_eye, spot.up);
        colour = 1.4 * mix(rainbow(spot, film), above, smoothstep(-0.2, 0.2, rise));
    } else {
        // The colour of the big ones follows the height on the card, the small ones are mixed.
        bool big = draw < LARGE.y;
        film.lean = (big ? vec2(0.7, 0.05) : vec2(0.12)) * (random2(disc.cell, 21u) - 0.5);
        film.across = 1.5708 + (big ? 0.3 : 3.1416) * (random(disc.cell, 23u) - 0.5);
        film.spacing = big ? 1.5 : mix(1.2, 2.1, random(disc.cell, 24u));
        film.smear = big ? 0.24 : 0.34;
        colour = rainbow(spot, film);
    }
    // It is lit or it is not, there is little in between.
    return colour * smoothstep(0.04, 0.30, max(colour.r, max(colour.g, colour.b)));
}

vec4 coating(Spot spot, vec3 printed) {
    // The discs outshine dark colours, only solid black hides them.
    float open = smoothstep(0.002, 0.03, max(printed.r, max(printed.g, printed.b)));
    vec3 clear = through(printed) * mix(0.15, 0.75, open) + 0.25 * open;
    vec3 light = 0.5 * shine(spot, 0.06 * spot.at, 0.22) * through(printed);

    Disc large = disc_at(spot.at, 20.0, LARGE, vec3(0.0215, 0.0118, 0.0064), 11u);
    if (large.inside > 0.0) {
        // Unlit ones stay visible as grey discs.
        light += large.inside * (10.0 * flash(spot, large) + 0.12) * clear;
    }

    // Dust gathers in clouds. It always glimmers, and now and then a grain flashes.
    float cloud = noise(4.0 * spot.at + 64.0 * seed, 31u);
    vec3 dust = vec3(0.04, 0.16, 0.50) * (0.25 + 2.2 * cloud * cloud * cloud);
    Disc star = disc_at(spot.at, 60.0, dust, vec3(0.0027, 0.0020, 0.0014), 41u);
    float bright = random(star.cell, 53u);
    vec3 tint = mix(vec3(1.0), vec3(1.0, 0.7, 0.75), random(star.cell, 54u));
    vec2 lean = 0.7 * (random2(star.cell, 51u) - 0.5);
    vec3 twinkle = 8.0 * shine(spot, lean, 0.2) + 0.5 + 3.0 * bright * bright;
    light += star.inside * tint * twinkle * clear;

    // White letters stay white.
    float white = smoothstep(0.5, 0.9, min(printed.r, min(printed.g, printed.b)));
    return vec4(light, mix(0.82, 0.5, large.inside * (1.0 - white)));
}
