// Dragonscale foil: columns of rainbow under the ink, and on top of it raised clear scales like
// the skin of a lizard.

// The scales sit in rows that fall to the right, and they lean over.
const mat2 ROWS = mat2(17.3, 6.8, 4.3, 20.8);

struct Scale {
    vec2 cell;   // different for every scale
    float inner; // how far inside its rounded outline; scales measure about 1 across
    vec2 inward; // the way there, shorter where several edges are equally near
};

Scale scale(vec2 at) {
    vec2 home = floor(at);
    vec2 to_nearest = vec2(9.0);
    vec2 nearest = home;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 cell = home + vec2(x, y);
            vec2 way = cell + 0.22 + 0.56 * random2(cell, 3u) - at;
            if (dot(way, way) < dot(to_nearest, to_nearest)) {
                to_nearest = way;
                nearest = cell;
            }
        }
    }
    // Adding up all edges, the near ones most, rounds the corners off.
    const float SHARP = 20.0;
    float total = 0.0;
    vec2 inward = vec2(0.0);
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            if (x == 0 && y == 0) continue;
            vec2 cell = nearest + vec2(x, y);
            vec2 way = cell + 0.22 + 0.56 * random2(cell, 3u) - at;
            vec2 outward = normalize(way - to_nearest);
            float share = exp(-SHARP * dot(0.5 * (way + to_nearest), outward));
            total += share;
            inward -= share * outward;
        }
    }
    return Scale(nearest, -log(total) / SHARP, inward / total);
}

vec4 coating(Spot spot, vec3 printed) {
    float place = 7.0 * spot.at.x + 0.6 * noise(vec2(4.0 * spot.at.x, seed), 4u);
    float column = floor(place);
    float in_column = place - column - 0.5;
    float strong = random(vec2(column, seed), 6u);
    float wide = mix(0.18, 0.40, random(vec2(column, seed), 7u));
    Film film;
    // Every column has a lean of its own and is a little hollow, which gives it a single hue.
    film.lean = vec2(0.14 * (strong - 0.5) - 0.09 * in_column, 0.0);
    film.across = 0.0;
    film.spacing = 1.0;
    film.smear = 0.45;
    film.focus = 0.10;
    film.white = 1.6;
    vec3 light = 2.6 * rainbow(spot, film) * pow(printed, vec3(0.9));
    light *= 1.0 - smoothstep(wide - 0.10, wide + 0.10, abs(in_column));
    light *= 0.4 + 0.9 * strong;

    // The scales are clear varnish with a flat top and sloping rims. The gaps are duller, so they
    // catch less light, but from farther away.
    Scale here = scale(ROWS * spot.at + 11.0 * seed);
    float soft = max(0.03, 12.0 * dot_size / height);
    float top = smoothstep(-soft, soft, here.inner - 0.06);
    float rim = top * (1.0 - smoothstep(0.10, 0.26, here.inner)) * visible(200.0);
    vec2 inward = transpose(ROWS) * here.inward / 20.0;
    vec2 lean = 0.04 * (random2(here.cell, 9u) - 0.5) - (0.02 + 0.12 * rim) * inward;
    vec3 glare = shine(spot, top * lean, mix(0.42, 0.20, top));
    light += mix(0.17, 0.36 + 0.18 * rim, top) * dot(glare, vec3(0.33));
    return vec4(light, 0.80);
}
