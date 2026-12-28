// Embossed foil: an ordinary foil card, and pressed onto it the emblem of Jurassic Park, cut out
// of a clear film that looks like broken glass.

// The ring round the skeleton.
const vec2 MIDDLE = vec2(0.0006, 0.0508);
const float RADIUS = 0.3073;
const float HALF_WIDE = 0.0090;

const int CORNERS = 225;
// The outline of the skeleton in thousandths of the card's height, traced from Scryfall's
// pictures. All cards have the same one. Only the ways to the holes and back are longer than 120.
const vec2 SKELETON[CORNERS] = vec2[CORNERS](
    vec2(264, 59), vec2(262, 49), vec2(240, 17), vec2(229, 13), vec2(205, -1), vec2(221, 23),
    vec2(207, 9), vec2(217, 29), vec2(195, 7), vec2(201, 31), vec2(175, 2), vec2(186, 32),
    vec2(160, 4), vec2(168, 35), vec2(150, 8), vec2(159, 37), vec2(139, 13), vec2(149, 39),
    vec2(123, 13), vec2(137, 43), vec2(108, 18), vec2(121, 46), vec2(98, 19), vec2(110, 50),
    vec2(90, 32), vec2(99, 53), vec2(82, 52), vec2(83, 61), vec2(78, 59), vec2(72, 72),
    vec2(59, 84), vec2(40, 83), vec2(17, 89), vec2(0, 81), vec2(21, 59), vec2(29, 38), vec2(23, 28),
    vec2(11, 27), vec2(23, 16), vec2(30, 22), vec2(24, 7), vec2(37, 16), vec2(29, -2), vec2(44, 5),
    vec2(35, -13), vec2(56, 1), vec2(46, -23), vec2(64, -6), vec2(55, -33), vec2(74, -19),
    vec2(67, -43), vec2(88, -25), vec2(77, -53), vec2(94, -29), vec2(89, -57), vec2(96, -52),
    vec2(112, -16), vec2(110, -62), vec2(133, -35), vec2(124, -65), vec2(135, -53), vec2(145, -62),
    vec2(135, -95), vec2(115, -107), vec2(81, -107), vec2(54, -98), vec2(9, -55), vec2(-78, -6),
    vec2(-92, 9), vec2(-102, 35), vec2(-115, -6), vec2(-116, 26), vec2(-121, 35), vec2(-125, 5),
    vec2(-132, -17), vec2(-135, 24), vec2(-161, -37), vec2(-188, -47), vec2(-174, -15),
    vec2(-182, 3), vec2(-187, -31), vec2(-200, -52), vec2(-207, -74), vec2(-203, -18),
    vec2(-209, -24), vec2(-224, -31), vec2(-228, -50), vec2(-215, -69), vec2(-228, -63),
    vec2(-231, -86), vec2(-218, -101), vec2(-203, -84), vec2(-180, -95), vec2(-147, -83),
    vec2(-139, -58), vec2(-142, -37), vec2(-122, -24), vec2(-104, -23), vec2(-83, -35),
    vec2(-109, -36), vec2(-120, -51), vec2(-104, -42), vec2(-88, -43), vec2(-70, -50),
    vec2(-63, -62), vec2(-87, -54), vec2(-99, -56), vec2(-118, -75), vec2(-121, -107),
    vec2(-108, -97), vec2(-104, -83), vec2(-85, -81), vec2(-65, -84), vec2(-47, -97),
    vec2(-43, -113), vec2(-40, -130), vec2(-45, -147), vec2(-50, -132), vec2(-65, -119),
    vec2(-72, -119), vec2(-94, -133), vec2(-111, -129), vec2(-118, -136), vec2(-151, -148),
    vec2(-160, -158), vec2(-215, -165), vec2(-258, -116), vec2(-288, -53), vec2(-303, 10),
    vec2(-305, 60), vec2(-298, 46), vec2(-292, 35), vec2(-284, 61), vec2(-275, 58), vec2(-264, 42),
    vec2(-260, 62), vec2(-246, 50), vec2(-253, 74), vec2(-238, 66), vec2(-230, 80), vec2(-235, 98),
    vec2(-225, 101), vec2(-214, 94), vec2(-222, 120), vec2(-200, 112), vec2(-209, 136),
    vec2(-195, 133), vec2(-209, 157), vec2(-202, 164), vec2(-177, 157), vec2(-194, 193),
    vec2(-177, 198), vec2(-161, 189), vec2(-141, 188), vec2(-149, 203), vec2(-166, 217),
    vec2(-147, 227), vec2(-116, 210), vec2(-121, 227), vec2(-132, 240), vec2(-126, 248),
    vec2(-92, 236), vec2(-52, 246), vec2(-18, 256), vec2(5, 268), vec2(23, 253), vec2(43, 249),
    vec2(49, 231), vec2(65, 226), vec2(75, 213), vec2(102, 194), vec2(115, 180), vec2(180, 139),
    vec2(228, 114), vec2(259, 73), vec2(264, 59), vec2(30, 215), vec2(21, 210), vec2(17, 201),
    vec2(27, 172), vec2(10, 159), vec2(6, 150), vec2(15, 137), vec2(25, 133), vec2(38, 139),
    vec2(54, 170), vec2(52, 188), vec2(44, 210), vec2(30, 215), vec2(264, 59), vec2(77, 182),
    vec2(71, 178), vec2(78, 141), vec2(67, 125), vec2(92, 98), vec2(105, 94), vec2(125, 111),
    vec2(129, 128), vec2(105, 154), vec2(92, 175), vec2(77, 182), vec2(264, 59), vec2(140, 109),
    vec2(123, 102), vec2(123, 92), vec2(138, 86), vec2(158, 86), vec2(165, 92), vec2(158, 104),
    vec2(140, 109), vec2(264, 59), vec2(-147, -109), vec2(-179, -115), vec2(-183, -128),
    vec2(-166, -131), vec2(-151, -127), vec2(-144, -117), vec2(-147, -109), vec2(264, 59),
    vec2(-270, -27), vec2(-271, -51), vec2(-252, -70), vec2(-247, -70), vec2(-248, -47),
    vec2(-270, -27)
);

// The way to the nearest edge of the emblem, and how far it is: negative inside.
vec3 to_emblem(vec2 at) {
    vec2 from_middle = at - MIDDLE;
    float away = length(from_middle);
    float past = abs(away - RADIUS) - HALF_WIDE;
    vec3 ring = vec3(from_middle / away * sign(away - RADIUS), past);
    if (away > RADIUS) return ring;

    vec2 nearest = vec2(9.0);
    bool inside = false;
    vec2 from = 0.001 * SKELETON[CORNERS - 1];
    for (int i = 0; i < CORNERS; i++) {
        vec2 to = 0.001 * SKELETON[i];
        vec2 side = to - from;
        vec2 here = at - from;
        float size = dot(side, side);
        vec2 way = here - side * clamp(dot(here, side) / size, 0.0, 1.0);
        if (size < 0.0144 && dot(way, way) < dot(nearest, nearest)) nearest = way;
        if ((from.y > at.y) != (to.y > at.y) && here.x < here.y * side.x / side.y) inside = !inside;
        from = to;
    }
    past = length(nearest);
    vec3 skeleton = vec3(nearest / max(past, 1e-5), past) * (inside ? -1.0 : 1.0);
    return skeleton.z < ring.z ? skeleton : ring;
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

    vec3 edge = to_emblem(spot.at);
    float pixel = dot_size / height;
    float covers = 1.0 - smoothstep(-pixel, pixel, edge.z);
    if (covers == 0.0) return vec4(light, kept);

    // Pieces of broken glass: cells cut in two, which gives them pointed corners.
    const float CELLS = 20.0;
    uint salt = 32u * uint(seed);
    vec2 fine = CELLS * spot.at;
    Shard piece = shard(fine, salt);
    vec2 way = piece.cell + random2(piece.cell, salt) - fine;
    float cut = 6.2832 * random(piece.cell, salt + 1u);
    piece.cell.x += 64.0 * step(0.0, dot(way, vec2(cos(cut), sin(cut))));
    // Each has one flat colour, as if all of it were at its middle.
    way /= CELLS;
    Spot middle = spot;
    middle.place += (way.x * spot.right + way.y * spot.up) * height / window.y;
    middle.to_eye = normalize(vec3(0.0, 0.0, EYE) - middle.place);
    // Its grooves run in a direction of their own and are more or less fine. So it catches the
    // light of a lamp or does not, and in another colour than its neighbours.
    Film film;
    film.lean = lean + 0.05 * (random2(piece.cell, salt + 2u) - 0.5);
    film.across = 3.1416 * random(piece.cell, salt + 3u);
    film.spacing = mix(0.62, 1.00, random(piece.cell, salt + 4u));
    film.smear = 0.11;
    film.focus = 0.05;
    film.white = 0.0;
    vec3 splinters = rainbow(middle, film);
    // The brightest lamp leads, or their colours would mix.
    float most = max(max(splinters.r, splinters.g), max(splinters.b, 0.001));
    splinters *= 2.4 * splinters / most;

    // Where a lamp is mirrored, all of them turn white. The film has fine wrinkles there, and its
    // edge is pressed down, which leaves a bright line.
    vec2 peel = 0.007 * visible(140.0) * noise_slope(140.0 * spot.at, 7u);
    peel += 0.25 * visible(500.0) * edge.xy * smoothstep(-0.0025, 0.0, edge.z);
    vec3 mirrored = vec3(0.9, 1.2, 1.5) * shine(spot, lean + peel, 0.13);
    splinters = splinters * exp(-2.0 * mirrored.g) + mirrored;
    // At rest the art is to be seen, with only a glimmer on it.
    splinters *= mix(0.6, 1.0, lit);
    return mix(vec4(light, kept), vec4(0.3 * light + splinters, 0.74), covers);
}
