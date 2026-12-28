// Raised foil: Avatar Aang stands out from his card in glossy relief, on both sides. Behind him
// lies a quiet film with planets and star dust, like that of galaxy foil.

// A rounded limb of the figure, with half its width at both ends.
struct Limb {
    vec2 from;
    vec2 to;
    vec2 wide;
};

// The front comes first, then the right half of the back, which is the same on both sides.
const int LIMBS = 28;
const int FRONT = 16;
const Limb FIGURE[LIMBS] = Limb[LIMBS](
    Limb(vec2(0.031, 0.249), vec2(0.031, 0.240), vec2(0.043, 0.057)),
    Limb(vec2(0.036, 0.209), vec2(0.078, 0.140), vec2(0.050, 0.051)),
    Limb(vec2(-0.120, 0.303), vec2(-0.128, 0.282), vec2(0.004, 0.004)),
    Limb(vec2(-0.123, 0.266), vec2(-0.041, 0.231), vec2(0.007, 0.017)),
    Limb(vec2(-0.046, 0.231), vec2(0.015, 0.191), vec2(0.012, 0.023)),
    Limb(vec2(0.097, 0.190), vec2(0.139, 0.181), vec2(0.031, 0.027)),
    Limb(vec2(0.112, 0.254), vec2(0.122, 0.155), vec2(0.005, 0.010)),
    Limb(vec2(0.144, 0.258), vec2(0.138, 0.201), vec2(0.005, 0.009)),
    Limb(vec2(0.182, 0.236), vec2(0.147, 0.181), vec2(0.006, 0.009)),
    Limb(vec2(0.204, 0.199), vec2(0.159, 0.181), vec2(0.004, 0.010)),
    Limb(vec2(0.082, 0.243), vec2(0.080, 0.223), vec2(0.006, 0.009)),
    Limb(vec2(-0.006, 0.110), vec2(0.124, 0.118), vec2(0.030, 0.026)),
    Limb(vec2(-0.034, 0.103), vec2(-0.011, 0.079), vec2(0.021, 0.027)),
    Limb(vec2(0.026, 0.080), vec2(0.051, 0.031), vec2(0.015, 0.012)),
    Limb(vec2(0.146, 0.100), vec2(0.183, 0.081), vec2(0.031, 0.014)),
    Limb(vec2(0.187, 0.080), vec2(0.225, 0.037), vec2(0.009, 0.009)),
    Limb(vec2(0.000, 0.303), vec2(0.000, 0.253), vec2(0.065, 0.065)),
    Limb(vec2(0.070, 0.264), vec2(0.066, 0.240), vec2(0.011, 0.009)),
    Limb(vec2(0.000, 0.229), vec2(0.000, 0.210), vec2(0.043, 0.042)),
    Limb(vec2(0.021, 0.187), vec2(0.097, 0.160), vec2(0.014, 0.021)),
    Limb(vec2(0.106, 0.153), vec2(0.161, 0.094), vec2(0.025, 0.029)),
    Limb(vec2(0.113, 0.139), vec2(0.186, 0.063), vec2(0.019, 0.041)),
    Limb(vec2(0.171, 0.065), vec2(0.268, 0.007), vec2(0.043, 0.034)),
    Limb(vec2(0.174, 0.098), vec2(0.261, 0.056), vec2(0.006, 0.019)),
    Limb(vec2(0.054, 0.114), vec2(0.135, 0.123), vec2(0.014, 0.016)),
    Limb(vec2(0.074, 0.041), vec2(0.155, 0.064), vec2(0.013, 0.015)),
    Limb(vec2(0.000, 0.063), vec2(0.000, 0.079), vec2(0.010, 0.006)),
    Limb(vec2(0.000, 0.052), vec2(0.000, -0.005), vec2(0.014, 0.006))
);

// Small round things on the film, one or none in every cell of a grid. The smaller the radius
// drawn at random, the more there are. Gives how much of this point one covers, and its cell.
vec3 disc_at(vec2 at, float cells, float share, float radius, uint salt) {
    vec3 found = vec3(0.0);
    float pixel = dot_size / height;
    vec2 grid = at * cells + 64.0 * seed;
    vec2 home = floor(grid - 0.5);
    for (int i = 0; i < 4; i++) {
        vec2 cell = home + vec2(i & 1, i >> 1);
        float draw = random(cell, salt) / share;
        if (draw >= 1.0) continue;
        float own = radius * mix(1.0, 0.4, sqrt(draw));
        float drawn = max(own, 0.6 * pixel);
        float away = distance(grid, cell + random2(cell, salt + 1u)) / cells;
        float inside = clamp((drawn - away) / pixel + 0.5, 0.0, 1.0) * own * own / (drawn * drawn);
        if (inside > found.x) found = vec3(inside, cell);
    }
    return found;
}

// Around the figure, the film turns silver under a lamp, and here and there a star flashes.
vec4 starry(Spot spot, vec3 printed) {
    vec2 lean = 0.06 * spot.at + 0.02 * grain(spot.at, 450.0);
    vec3 clear = 0.8 * through(printed);
    vec3 light = shine(spot, lean, 0.22) * (clear + 0.05) + 0.8 * varnish(spot, lean);
    // The stars hardly show in the dark text box, and stay out of the two lines at the bottom.
    clear = spot.at.y < -0.434 ? vec3(0.0) : max(clear - 0.05, 0.0);

    vec3 planet = disc_at(spot.at, 20.0, 0.18, 0.012, 11u);
    Film film;
    film.lean = 0.6 * (random2(planet.yz, 21u) - 0.5);
    film.across = 6.2832 * random(planet.yz, 23u);
    film.spacing = 1.5;
    film.smear = 0.30;
    film.focus = 0.03;
    film.white = 0.4;
    light += planet.x * (3.5 * rainbow(spot, film) + 0.05) * clear;

    vec3 star = disc_at(spot.at, 60.0, 0.32, 0.0026, 41u);
    vec2 glint = 0.7 * (random2(star.yz, 51u) - 0.5);
    light += star.x * (7.0 * shine(spot, glint, 0.2) + 0.3) * clear;

    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    return vec4(light, 1.0 - 0.36 * smoothstep(0.05, 0.7, bright));
}

// The figure is under thick varnish, with a crinkle like that of beaten metal. It follows what
// is drawn there and falls off steeply at the edge.
vec4 relief(Spot spot, float inside, vec2 outward) {
    const vec2 STEP = vec2(0.0028, 0.0);
    vec2 slope = vec2(dot(ink(spot.at + STEP.xy) - ink(spot.at - STEP.xy), vec3(0.33)),
                      dot(ink(spot.at + STEP.yx) - ink(spot.at - STEP.yx), vec3(0.33)));
    float edge = inside / 0.0022;
    slope -= 1.2 * outward * exp(-edge * edge);
    vec2 lean = vec2(0.12, 0.07) * spot.at - 0.3 * visible(300.0) * slope;
    vec2 coarse = 110.0 * turned(spot.at, 0.6);
    vec2 fine = 240.0 * turned(spot.at, 1.1);
    lean += 0.07 * visible(110.0) * (vec2(noise(coarse, 7u), noise(coarse, 8u)) - 0.5);
    lean += 0.045 * visible(240.0) * (vec2(noise(fine, 9u), noise(fine, 10u)) - 0.5);
    vec3 gloss = shine(spot, lean, 0.03);
    return vec4(5.0 * gloss * dot(gloss, vec3(0.33)), 0.85);
}

vec4 coating(Spot spot, vec3 printed) {
    // The front is red and orange, the back blue and violet.
    vec3 there = ink(vec2(0.325, 0.18));
    bool back = there.b > there.r;
    vec2 at = back ? vec2(abs(spot.at.x), spot.at.y) : spot.at;
    float inside = -1.0;
    vec2 outward = vec2(0.0);
    for (int i = 0; i < LIMBS; i++) {
        if (back == (i < FRONT)) continue;
        Limb limb = FIGURE[i];
        vec2 bone = limb.to - limb.from;
        float along = clamp(dot(at - limb.from, bone) / dot(bone, bone), 0.0, 1.0);
        vec2 way = at - limb.from - along * bone;
        float depth = mix(limb.wide.x, limb.wide.y, along) - length(way);
        if (depth > inside) {
            inside = depth;
            outward = way / max(length(way), 1e-5);
        }
    }
    if (back && spot.at.x < 0.0) outward.x = -outward.x;
    float pixel = dot_size / height;
    float raised = smoothstep(-pixel, pixel, inside);
    if (raised == 0.0) return starry(spot, printed);
    vec4 figure = relief(spot, inside, outward);
    return raised == 1.0 ? figure : mix(starry(spot, printed), figure, raised);
}
