// Confetti foil: a film covered with tiny round discs, each of which glitters by itself. The
// figures are printed on white, so that only what is behind and around them glitters.

const float CELLS = 245.0;  // of the grid in which the discs lie, in the height of the card
const float RADIUS = 0.82;  // of a disc, in cells
// The film repeats like wallpaper after so many cells, and every card shows another part of it.
const vec2 REPEAT = vec2(56.0, 111.0);

// The cell of the disc that lies on top here, and where the middle of that disc is.
struct Disc {
    vec2 cell;
    vec2 middle;
};

Disc disc_at(vec2 at) {
    vec2 grid = CELLS * at + 64.0 * seed;
    vec2 home = floor(grid);
    Disc top = Disc(home, at);
    float highest = 0.0;
    for (int i = 0; i < 9; i++) {
        vec2 next = home + vec2(i % 3, i / 3) - 1.0;
        vec2 cell = mod(next, REPEAT);
        vec2 middle = random2(cell, 61u);
        float above = fract(61.0 * middle.x + 17.0 * middle.y);
        vec2 way = next + middle - grid;
        if (above > highest && dot(way, way) < RADIUS * RADIUS) {
            highest = above;
            top = Disc(cell, at + way / CELLS);
        }
    }
    return top;
}

// How much the picture is speckled here, from 0 to 1, which tells where the film is. Taken from
// two squares side by side, whose corners cancel out wherever just one edge runs through.
float speckled(vec2 at) {
    const vec2 ACROSS = vec2(0.0073, 0.0027);
    const vec2 UP = vec2(-0.0027, 0.0073);
    vec3 differs[3];
    vec3 mean = vec3(0.001);
    for (int i = 0; i < 3; i++) {
        vec2 here = at + float(i - 1) * ACROSS;
        vec2 low = here - 0.5 * UP;
        vec2 high = here + 0.5 * UP;
        vec3 below = textureLod(picture, vec2(low.x / ASPECT + 0.5, 0.5 - low.y), 1.0).rgb;
        vec3 above = textureLod(picture, vec2(high.x / ASPECT + 0.5, 0.5 - high.y), 1.0).rgb;
        differs[i] = below - above;
        mean += (below + above) / 6.0;
    }
    float brightest = max(mean.r, max(mean.g, mean.b));
    vec3 hue = normalize(mean);
    float film = 1.0;
    for (int i = 0; i < 2; i++) {
        vec3 differ = (differs[i] - differs[i + 1]) / (0.12 + brightest);
        film = min(film, smoothstep(0.14, 0.20, length(differ)));
        // Hair and lace only vary in brightness, the discs in hue as well.
        film = min(film, smoothstep(0.05, 0.08, length(differ - dot(differ, hue) * hue)));
    }
    return film;
}

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    Disc disc = disc_at(spot.at);
    // White letters cover the film.
    float white = smoothstep(0.45, 0.75, min(printed.r, min(printed.g, printed.b)));
    float film = speckled(disc.middle) * (1.0 - white);

    // Neighbours share the colour of one wide rainbow, but every disc lies a little askew. So
    // while the card tilts, now this one and now that one throws the light of a lamp to the eye.
    float seen = visible(320.0);
    vec2 askew = random2(disc.cell, 63u) - 0.5;
    vec3 colour = iris(spot, lean + 0.12 * askew, 0.62, 0.35);
    vec3 flash = shine(spot, lean + 1.1 * askew, 0.19);
    float on = mix(0.25, smoothstep(0.10, 0.40, flash.g), seen);
    vec3 glitter = colour * (0.6 + 3.0 * on) + 2.2 * on * flash;
    vec3 light = film * glitter * (0.06 + 0.94 * pow(printed, vec3(0.8)));
    light += 1.4 * varnish(spot, lean);
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    return vec4(light, 1.0 - film * 0.28 * smoothstep(0.02, 0.5, bright));
}
