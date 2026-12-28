// Textured foil, as on the seven costumes of Spider-Man: ordinary foil with a fine relief pressed
// into it, which makes it satin. Only the hero is smooth, under a thick coat of varnish.

const int CORNERS = 77;
// The outline of the hero, traced from the picture. All seven cards have the same drawing.
const vec2 HERO[CORNERS] = vec2[CORNERS](
    vec2(-0.095, 0.410), vec2(-0.078, 0.407), vec2(-0.063, 0.394), vec2(-0.053, 0.372), vec2(-0.056, 0.293),
    vec2(-0.004, 0.296), vec2(0.078, 0.322), vec2(0.056, 0.338), vec2(0.002, 0.342), vec2(-0.016, 0.357),
    vec2(-0.011, 0.390), vec2(0.042, 0.392), vec2(0.049, 0.370), vec2(0.068, 0.361), vec2(0.116, 0.357),
    vec2(0.171, 0.327), vec2(0.170, 0.312), vec2(0.224, 0.252), vec2(0.241, 0.212), vec2(0.274, 0.173),
    vec2(0.279, 0.220), vec2(0.298, 0.250), vec2(0.318, 0.241), vec2(0.338, 0.214), vec2(0.346, 0.184),
    vec2(0.334, 0.130), vec2(0.340, 0.100), vec2(0.334, 0.079), vec2(0.306, 0.062), vec2(0.288, 0.071),
    vec2(0.246, 0.128), vec2(0.205, 0.168), vec2(0.175, 0.183), vec2(0.174, 0.099), vec2(0.158, 0.068),
    vec2(0.131, 0.047), vec2(0.100, 0.001), vec2(0.150, 0.002), vec2(0.162, -0.010), vec2(0.165, -0.032),
    vec2(0.141, -0.067), vec2(0.121, -0.072), vec2(0.090, -0.065), vec2(0.032, -0.035), vec2(-0.017, -0.028),
    vec2(-0.132, -0.032), vec2(-0.160, -0.025), vec2(-0.239, 0.036), vec2(-0.243, 0.054), vec2(-0.234, 0.071),
    vec2(-0.103, 0.093), vec2(-0.043, 0.088), vec2(-0.063, 0.112), vec2(-0.145, 0.151), vec2(-0.174, 0.181),
    vec2(-0.209, 0.176), vec2(-0.244, 0.184), vec2(-0.291, 0.199), vec2(-0.293, 0.210), vec2(-0.333, 0.215),
    vec2(-0.346, 0.232), vec2(-0.337, 0.238), vec2(-0.274, 0.235), vec2(-0.270, 0.257), vec2(-0.241, 0.274),
    vec2(-0.240, 0.292), vec2(-0.216, 0.307), vec2(-0.233, 0.381), vec2(-0.224, 0.391), vec2(-0.213, 0.385),
    vec2(-0.187, 0.310), vec2(-0.158, 0.268), vec2(-0.113, 0.283), vec2(-0.131, 0.311), vec2(-0.143, 0.350),
    vec2(-0.142, 0.379), vec2(-0.126, 0.401)
);

// The way to the nearest place of that outline, and how far it is: negative inside.
vec3 to_outline(vec2 at) {
    if (at.y < -0.08) return vec3(0.0, 0.0, 1.0);
    vec2 nearest = vec2(9.0);
    bool inside = false;
    vec2 from = HERO[CORNERS - 1];
    for (int i = 0; i < CORNERS; i++) {
        vec2 to = HERO[i];
        vec2 side = to - from;
        vec2 here = at - from;
        vec2 way = side * clamp(dot(here, side) / dot(side, side), 0.0, 1.0) - here;
        if (dot(way, way) < dot(nearest, nearest)) nearest = way;
        if ((from.y > at.y) != (to.y > at.y) && here.x < here.y * side.x / side.y) inside = !inside;
        from = to;
    }
    float away = length(nearest);
    return vec3(nearest / max(away, 1e-5), inside ? -away : away);
}

float lightness(vec3 light) {
    return dot(light, vec3(0.3, 0.5, 0.2));
}

// The embossed speed lines, flat wedges that point to the hero: how they lean, and 1 on them.
vec3 speed_lines(vec2 at) {
    const vec2 HEART = vec2(-0.010, 0.135);
    const float LINES = 150.0;
    vec2 ray = at - HEART;
    float away = length(ray);
    float turn = LINES * atan(ray.y, ray.x) / 6.2832;
    vec2 own = random2(vec2(floor(turn), 0.0), 91u) - 0.5;
    float tip = 0.25 + 0.20 * own.x;
    float width = (0.35 + own.y) * smoothstep(tip, tip + 0.14, away);
    float covers = smoothstep(0.0, 0.2, width - abs(2.0 * fract(turn) - 1.0));
    covers *= smoothstep(-0.32, -0.18, at.y);
    vec2 along = ray / away;
    return covers * vec3(1.2 * own.x * vec2(-along.y, along.x) + 0.8 * own.y * along, 1.0);
}

vec4 coating(Spot spot, vec3 printed) {
    vec2 at = spot.at;
    vec3 outline = to_outline(at);
    // One of his costumes is a paper bag over the head. Only that is orange here.
    vec3 head = ink(vec2(-0.097, 0.380));
    vec2 bag = at - vec2(-0.105, 0.346);
    bag = abs(bag) - vec2(0.072 - 0.148 * bag.y, 0.096);
    if (head.g > head.b + 0.08) outline.z = min(outline.z, max(bag.x, bag.y));
    // The varnish has a skin like the peel of an orange, and swells at the edge.
    vec2 peel = 0.006 * visible(190.0) * noise_slope(190.0 * at, 7u);
    peel += 0.5 * visible(800.0) * outline.xy * smoothstep(-0.004, 0.0, outline.z);
    // One can look through between his arm and his side.
    float gap = max(dot(at, vec2(-0.371, 0.928)) - 0.2083,
        max(dot(at, vec2(0.982, -0.189)) - 0.0473, dot(at, vec2(-0.835, -0.549)) + 0.1478));
    outline.z = max(outline.z, -gap);
    float hero = 1.0 - smoothstep(-0.001, 0.001, outline.z);

    float text = min(outside(at - vec2(0.0, 0.418), vec2(0.315, 0.030), 0.015),
        min(outside(at - vec2(0.0, -0.094), vec2(0.318, 0.034), 0.012),
            outside(at - vec2(0.0, -0.278), vec2(0.311, 0.151), 0.003)));
    float bright = lightness(printed);
    // The lines round the text and the numbers shine like the picture, but the letters do not.
    float numbers = outside(at - vec2(0.263, -0.422), vec2(0.058, 0.027), 0.010);
    float frame = min(abs(text + 0.004), abs(numbers + 0.004));
    frame = smoothstep(0.3, 0.6, bright) * (1.0 - smoothstep(0.004, 0.006, frame));
    text = min(text, numbers);
    text = (1.0 - smoothstep(-0.001, 0.001, text)) * (1.0 - hero);
    float scene = (1.0 - hero) * (1.0 - text);
    vec3 lines = scene * speed_lines(at);

    // No card is quite flat, and patches of the foil lie a little askew.
    vec2 lean = vec2(0.07, 0.04) * at;
    vec2 askew = vec2(noise(4.0 * at, 92u), noise(4.0 * at, 93u)) - 0.5;
    lean += mix(lines.xy + 0.25 * scene * askew, peel, hero);
    vec3 colours = iris(spot, lean, 1.3, 0.4);
    // It is woven like linen, and the lines of the drawing are pressed into it.
    vec2 press = vec2(lightness(ink(at + vec2(0.0016, 0.0))),
        lightness(ink(at + vec2(0.0, 0.0016)))) - bright;
    press *= 0.5 * scene * visible(400.0);
    vec2 linen = visible(700.0) * sin(6.2832 * 170.0 * at) + grain(at, 500.0);
    lean += (1.0 - hero) * (press + 0.011 * linen);
    vec3 glare = shine(spot, lean, mix(0.13, 0.04, hero));

    // Flat foil takes the colour of the ink on it, but what is pressed glints white.
    float sharp = max(lines.z, 0.6 * min(4.0 * length(press), 1.0));
    vec3 tint = mix(vec3(1.0), printed, scene * (1.0 - sharp));
    vec3 light = glare * tint * mix(0.35 + 0.7 * sharp, 4.0 * dot(glare, vec3(0.33)), hero);
    light += 2.4 * (1.0 + lines.z) * (scene + text * frame) * colours * colours * printed;
    float keeps = 1.0 - 0.58 * scene * smoothstep(-0.43, -0.38, at.y) - 0.4 * text * frame;
    return vec4(light, keeps - 0.6 * text * (1.0 - smoothstep(0.3, 0.8, bright)));
}
