// Fracture foil: the whole card glitters like crushed ice, every splinter on its own.

const float BORDER = 0.028; // how wide the bare silver is, in heights of the card

// One flat piece of the film.
struct Piece {
    vec2 number; // different for every piece
    float edge;  // how far away its nearest edge is, in heights of the card
};

Piece piece_at(vec2 at, uint salt) {
    // Shards cut into slices like a cake, so that thin triangles meet in a point.
    vec2 fine = turned(at, 0.4) * vec2(23.0, 36.0);
    Shard cake = shard(fine, salt);
    vec2 way = fine - cake.cell - random2(cake.cell, salt);
    float slices = 2.0 + floor(4.0 * random(cake.cell, salt + 1u));
    float slice = slices * (atan(way.y, way.x) / 6.2832 + random(cake.cell, salt + 2u));
    float to_cut = min(fract(slice), 1.0 - fract(slice)) * 6.2832 / slices;
    Piece piece = Piece(cake.cell, min(cake.edge, length(way) * sin(min(to_cut, 1.5))) / 29.0);
    piece.number.x += 128.0 * mod(floor(slice), slices);

    // Long ones across them, which makes slivers.
    Shard sliver = shard(turned(at, 1.5) * vec2(14.0, 44.0), salt + 3u);
    piece.number += 1024.0 * sliver.cell;
    piece.edge = min(piece.edge, sliver.edge / 26.0);

    // Large circles cut through all of that.
    for (int i = 0; i < 2; i++) {
        uint layer = salt + 4u + uint(i);
        vec2 grid = turned(at, float(i)) / 0.27;
        float radius = mix(0.25, 0.49, random(grid, layer));
        vec2 middle = 0.5 + (random2(grid, layer + 7u) - 0.5) * (1.0 - 2.0 * radius);
        float past = (length(fract(grid) - middle) - radius) * 0.27;
        if (past < 0.0) piece.number.y += 65536.0 * float(i + 1);
        piece.edge = min(piece.edge, abs(past));
    }

    // Small round dots lie scattered on top.
    vec2 grid = at / 0.027;
    vec2 middle = mix(vec2(0.2), vec2(0.8), random2(grid, salt + 6u));
    float past = (length(fract(grid) - middle) - 0.18) * 0.027;
    if (past < 0.0) piece.number = floor(grid) + 32768.0;
    piece.edge = past < 0.0 ? -past : min(piece.edge, past);
    return piece;
}

vec4 coating(Spot spot, vec3 printed) {
    uint salt = 32u * uint(seed);
    Piece piece = piece_at(spot.at, salt);

    // The border is bare silver, unless the art runs over it, which shows in its colour.
    float dullest = min(printed.r, min(printed.g, printed.b));
    float brightest = max(printed.r, max(printed.g, printed.b)) + 0.01;
    float inside = min(0.5 * ASPECT - abs(spot.at.x), 0.5 - spot.at.y);
    float strip = 1.0 - smoothstep(-0.432, -0.425, spot.at.y);
    float silver = (1.0 - smoothstep(BORDER - 0.001, BORDER + 0.001, inside)) * (1.0 - strip)
        * smoothstep(0.20, 0.45, dullest / brightest);
    // Black ink, the white of letters and the strip below let nothing through.
    float solid = max(strip, 1.0 - smoothstep(0.02, 0.10, brightest));
    solid = max(solid, smoothstep(0.75, 0.92, dullest));

    // Each piece leans its own way and has grooves that throw light to both sides, so with
    // every small turn some fall out of the light of a lamp and others into it.
    vec2 lean = 0.9 * (random2(piece.number, salt + 16u) - 0.5);
    float across = 3.1416 * random(piece.number, salt + 17u);
    vec2 aside = 0.22 * vec2(cos(across), sin(across));
    vec3 flash = shine(spot, lean + aside, 0.33) + shine(spot, lean - aside, 0.33);
    float on = smoothstep(0.07, 0.17, flash.g);
    // Close to an edge, a dot of the screen shows some of the next piece, which may be on or off.
    float own = clamp(0.5 + piece.edge * height / dot_size, 0.0, 1.0) * visible(110.0);
    vec3 light = -log(1.0 - 0.98 * mix(0.5, on, own)) * flash / (flash.g + 0.01);

    // One in three has finer grooves, which give it a colour.
    float coloured = own * step(0.66, random(piece.number, salt + 18u));
    Film film;
    film.lean = lean;
    film.across = across;
    film.spacing = 1.5;
    film.smear = 0.45;
    film.focus = 0.16;
    film.white = 0.3;
    light *= mix(1.0, 0.25, coloured);
    light += mix(0.5 * own, 2.0, coloured) * rainbow(spot, film);

    // At rest the art is to be seen, with only a glimmer on it.
    light *= mix(0.6, 1.0, lit);
    vec3 passed = 0.6 * through(printed) * (1.0 - solid);
    vec3 bare = 0.4 + 0.6 * printed / brightest;
    return vec4(light * mix(passed, bare, silver), mix(mix(0.72, 1.0, solid), 0.25, silver));
}
