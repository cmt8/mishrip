// Step-and-compleat foil: ordinary foil, and on top of all the ink a film with Phyrexian symbols
// in staggered rows. Every other row has grooves of its own, so that its colours differ.

// From one symbol to the next in its row, and to the nearest one straight above it.
const vec2 ACROSS = vec2(0.1416, -0.0009);
const vec2 UP = vec2(0.0012, 0.1779);

struct Symbol {
    float here; // how much of one covers this spot
    float red;  // whether it is of the kind that looks reddish in the picture, or greenish
};

// Dull enough that neither the dots of the print nor thin letters matter much.
vec3 seen_at(vec2 at, float blur) {
    return textureLod(picture, vec2(at.x / ASPECT + 0.5, 0.5 - at.y), blur).rgb;
}

// A circle with a stroke through it that gets thinner towards its ends.
float drawn(vec2 way) {
    float circle = abs(length(way) - 0.0180) - 0.0032;
    float stroke = abs(way.x) - 0.0036 * clamp((0.0345 - abs(way.y)) / 0.013, 0.0, 1.0);
    stroke = max(stroke, abs(way.y) - 0.0345);
    float soft = 0.6 * dot_size / height;
    return 1.0 - smoothstep(-soft, soft, min(circle, stroke));
}

// The symbols in the picture, which lie somewhere else on every card.
Symbol symbol_at(vec2 at) {
    // On a light text box they hardly show. Only the six cards in Phyrexian have one. They are
    // told apart by a colour in their art, and this is where a reddish symbol lies on each.
    const vec3 ART[6] = vec3[6](
        vec3(0.35, 0.37, 0.35), vec3(0.59, 0.68, 0.87), vec3(0.94, 0.97, 0.83),
        vec3(0.73, 0.39, 0.39), vec3(0.11, 0.10, 0.10), vec3(0.51, 0.76, 0.46)
    );
    const vec2 FIRST[6] = vec2[6](
        vec2(0.0098, 0.0700), vec2(0.0266, 0.0293), vec2(0.0540, 0.0288),
        vec2(0.0664, 0.0566), vec2(0.0304, 0.0065), vec2(-0.0135, 0.0096)
    );
    if (seen_at(vec2(0.0, -0.24), 6.0).g > 0.6) {
        vec3 art = seen_at(vec2(0.22, 0.15), 4.0);
        int card = 0;
        for (int i = 1; i < 6; i++) {
            if (distance(art, ART[i]) < distance(art, ART[card])) card = i;
        }
        vec2 way = at - FIRST[card];
        float row = floor(2.0 * way.y / UP.y + 0.5);
        way -= 0.5 * row * (UP + ACROSS);
        way -= floor(way.x / ACROSS.x + 0.5) * ACROSS;
        return Symbol(drawn(way), 1.0 - mod(row, 2.0));
    }
    // Nothing else repeats like they do. So on the others it is enough to look at the matching
    // places in the text box, where nothing hides them. Half way between two there is never one.
    const vec2 CORNER = vec2(-0.21, -0.385);
    vec2 home = at - floor((at.y - CORNER.y) / UP.y) * UP;
    home -= floor((home.x - CORNER.x) / ACROSS.x) * ACROSS;
    vec3 more = vec3(0.0);
    for (int i = 0; i < 5; i++) {
        float share = i % 2 == 0 ? 0.3333 : -0.5;
        more += share * seen_at(home + 0.5 * float(i) * ACROSS, 1.7);
    }
    // They all look yellowish.
    float yellow = 0.5 * (more.r + more.g) - more.b;
    return Symbol(smoothstep(0.015, 0.045, yellow), smoothstep(0.0, 0.05, more.r - more.g));
}

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 light = 0.95 * iris(spot, lean, 0.9, 0.7);
    light = mix(vec3(dot(light, vec3(0.33))), light, 0.75);
    // Light ink lets all of it through, black next to nothing.
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    light *= 0.004 + 0.996 * pow(printed, vec3(0.85));
    light += 0.8 * varnish(spot, lean);
    float kept = 1.0 - 0.32 * smoothstep(0.05, 0.8, bright);

    // Steep grooves in one direction, so that a symbol is of one colour, and not all are lit.
    Symbol symbol = symbol_at(spot.at);
    Film film;
    film.lean = vec2(0.0, 0.9);
    film.across = 1.3;
    film.spacing = mix(0.29, 0.34, symbol.red);
    film.smear = 0.32;
    film.focus = 0.05;
    film.white = 0.0;
    vec3 colour = rainbow(spot, film);
    // The brightest lamp leads, or their colours would mix.
    float most = max(max(colour.r, colour.g), max(colour.b, 0.001));
    colour *= 2.2 * colour / most;
    // On light ink a colour only shows by what it takes away. Letters stay bright, though.
    float strong = 1.0 - exp(-2.2 * most);
    vec4 on_symbol = vec4(0.5 * light + colour, kept * (1.0 - strong * mix(0.6, 0.25, bright)));
    return mix(vec4(light, kept), on_symbol, symbol.here * visible(150.0));
}
