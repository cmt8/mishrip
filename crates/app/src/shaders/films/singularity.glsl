// Singularity foil: brush strokes of rainbow film that whirl round the black hole of Sothera,
// the Supervoid. The hole itself is glossy varnish, and the black around it is satin.

const vec2 HOLE = vec2(-0.0095, 0.064);
const float RIM = 0.204;

// It is pointed at both ends. An end is an angle round the hole, in degrees, and how far it is
// from the middle.
struct Stroke {
    vec2 from;
    vec2 to;
    float wide; // half of what it measures where it is widest
};

const int STROKES = 20;
// Traced from the real card, as every copy has the same ones.
const Stroke VORTEX[STROKES] = Stroke[STROKES](
    Stroke(vec2(30.0, 0.370), vec2(88.0, 0.405), 0.016),
    Stroke(vec2(62.0, 0.345), vec2(142.0, 0.372), 0.010),
    Stroke(vec2(340.0, 0.335), vec2(400.0, 0.370), 0.013),
    Stroke(vec2(355.0, 0.300), vec2(435.0, 0.335), 0.020),
    Stroke(vec2(45.0, 0.290), vec2(128.0, 0.335), 0.014),
    Stroke(vec2(100.0, 0.300), vec2(168.0, 0.345), 0.007),
    Stroke(vec2(195.0, 0.345), vec2(262.0, 0.395), 0.010),
    Stroke(vec2(170.0, 0.350), vec2(236.0, 0.385), 0.006),
    Stroke(vec2(260.0, 0.305), vec2(322.0, 0.335), 0.012),
    Stroke(vec2(222.0, 0.300), vec2(292.0, 0.322), 0.014),
    Stroke(vec2(225.0, 0.332), vec2(300.0, 0.362), 0.006),
    Stroke(vec2(318.0, 0.283), vec2(360.0, 0.325), 0.020),
    Stroke(vec2(195.0, 0.226), vec2(285.0, 0.262), 0.024),
    Stroke(vec2(112.0, 0.218), vec2(222.0, 0.320), 0.021),
    Stroke(vec2(150.0, 0.292), vec2(215.0, 0.365), 0.009),
    Stroke(vec2(183.0, 0.243), vec2(232.0, 0.303), 0.007),
    Stroke(vec2(160.0, 0.265), vec2(200.0, 0.300), 0.004),
    Stroke(vec2(278.0, 0.214), vec2(372.0, 0.243), 0.012),
    Stroke(vec2(20.0, 0.228), vec2(105.0, 0.255), 0.009),
    Stroke(vec2(357.0, 0.263), vec2(445.0, 0.275), 0.009)
);

vec4 coating(Spot spot, vec3 printed) {
    vec2 from_hole = spot.at - HOLE;
    float away = max(length(from_hole), 1e-4);
    float angle = atan(from_hole.y, from_hole.x);
    float pixel = dot_size / height;

    // Every stroke has grooves of its own, so that neighbours differ in colour.
    float twist = 0.0;
    float spacing = 1.22;
    float bright = 0.6;
    float edges = 0.0;
    for (int i = 0; i < STROKES; i++) {
        Stroke stroke = VORTEX[i];
        float along = mod(degrees(angle) - stroke.from.x, 360.0) / (stroke.to.x - stroke.from.x);
        float middle = mix(stroke.from.y, stroke.to.y, along);
        float inside = 4.0 * stroke.wide * along * (1.0 - along) - abs(away - middle);
        float covers = smoothstep(-pixel, pixel, inside);
        float own = fract(0.618 * float(i)) - 0.5;
        twist = mix(twist, 1.3 * own, covers);
        spacing = mix(spacing, 1.22 + 0.3 * own, covers);
        bright = mix(bright, 1.2 + 0.8 * own, covers);
        float from_edge = inside / 0.0014;
        edges = max(edges * (1.0 - covers), exp(-from_edge * from_edge));
    }
    edges *= visible(350.0);
    // The bristles leave streaks.
    float streaks = noise(vec2(70.0 * away, 0.0) + 1.6 * from_hole / away, 3u) - 0.5;
    streaks *= visible(100.0);

    float brightest = max(printed.r, max(printed.g, printed.b));
    vec2 name = abs(spot.at - vec2(-0.0015, -0.301)) - vec2(0.272, 0.037);
    float in_hole = 1.0 - smoothstep(-pixel, pixel, away - RIM - 0.002);
    float in_name = 1.0 - smoothstep(-pixel, pixel, max(name.x, name.y));
    float varnish = in_hole * (1.0 - smoothstep(0.002, 0.05, brightest))
        + in_name * (1.0 - smoothstep(0.0005, 0.006, brightest));
    // The jet across the hole and the lettering are bare metal. Only their ink is so light that
    // no colour is missing in it.
    float metal = smoothstep(0.02, 0.06, min(printed.r, printed.g - 0.5 * printed.b));
    metal *= max(in_hole, step(spot.at.y, -0.19));

    // Light runs along the grooves, and its colour depends on their direction. So the colours
    // travel round the ring when the card tilts.
    Film film;
    film.lean = vec2(0.0);
    film.across = angle - 0.17 + twist + 0.5 * streaks;
    film.spacing = spacing;
    film.smear = 0.18;
    film.focus = 0.05;
    film.white = 1.0;
    vec3 ring = pow(printed, vec3(0.7)) * smoothstep(0.0, 0.1, brightest);
    ring *= 1.0 - smoothstep(0.38, 0.46, away);
    vec3 share = ring * (bright + 1.5 * edges) * (1.0 + 1.2 * streaks);
    // Bare metal is a patchwork of colours instead.
    float patches = noise(vec2(16.0, 9.0) * spot.at, 5u) - 0.5;
    film.lean.x = 0.5 * patches * metal;
    film.across = mix(film.across, 0.2, metal);
    film.smear = mix(film.smear, 0.5, metal);
    vec3 light = 6.5 * rainbow(spot, film) * mix(share, vec3(0.2), metal);
    // The real card has no pure green, only mint.
    light.b += 0.45 * light.g;

    // Where a lamp is mirrored, the film turns white and the black a flat grey.
    vec3 satin = shine(spot, 0.018 * grain(spot.at, 500.0), 0.22);
    light += (0.22 + 5.0 * satin * mix(ring, vec3(ring.b), 0.6)) * satin;
    // Satin is never as dark as varnish. The line with the artist would dim this, so undo that.
    light += vec3(0.022, 0.019, 0.024) * lit / credits(spot.at);
    light *= 1.0 - varnish;

    // The varnish bulges, which squeezes the lamp into a narrow band, and its surface is like the
    // peel of an orange.
    const vec2 BULGE = vec2(0.5, 0.87);
    vec2 lean = vec2(0.05, -0.06) + 0.7 * dot(from_hole, BULGE) * BULGE;
    lean += 0.008 * visible(120.0) * noise_slope(120.0 * spot.at, 7u);
    vec3 gloss = shine(spot, lean, 0.03);
    light += 2.0 * varnish * gloss * dot(gloss, vec3(0.33));
    return vec4(light, mix(0.45, 0.40, metal));
}
