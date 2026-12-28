// Mana foil: the five mana symbols are pressed into the film all over the card, each in a ring.
// They are smooth and the rest is satin, so they stay dark where a lamp makes the card glare, and
// flash where it is mirrored. Level grooves draw every lamp out into a narrow upright streak.

float oval(vec2 at, vec2 size) {
    return (length(at / size) - 1.0) * min(size.x, size.y);
}

// A ball with a pointed top.
float drop(vec2 at, float radius, float top) {
    float rise = radius / top;
    vec2 flank = vec2(sqrt(1.0 - rise * rise), rise);
    at.x = abs(at.x);
    return at.y * flank.x > at.x * flank.y ? dot(at, flank) - radius : length(at) - radius;
}

// How far a point is outside a mana symbol, which reaches from about -1 to 1.
float symbol(vec2 at, int which) {
    float away = length(at);
    float angle = atan(at.y, at.x);
    if (which == 0) { // the sun
        float ray = abs(fract(1.2732 * (angle + 0.44 * away) + 0.155) - 0.5);
        float rays = 0.785 * away * ray - 0.34 * (0.98 - away);
        return min(away - 0.35, max(rays, 0.42 - away));
    }
    if (which == 1) { // the drop of water
        float up = max(at.y + 0.32, 0.0);
        float body = drop(at + vec2(0.01 - 0.12 * up * up, 0.32), 0.50, 1.11);
        return max(body, -oval(at - vec2(0.29, -0.21), vec2(0.09, 0.19)));
    }
    if (which == 2) { // the skull
        float side = abs(at.x);
        float bone = oval(at - vec2(0.0, 0.24), vec2(0.82, 0.61));
        bone = min(bone, max(side - 0.37, abs(at.y + 0.50) - 0.32));
        float eyes = oval(vec2(side - 0.42, at.y - 0.09), vec2(0.26, 0.19));
        float nose = oval(at + vec2(0.0, 0.26), vec2(0.13, 0.20));
        float gaps = max(abs(side - 0.14) - 0.045, at.y + 0.56);
        return max(bone, -min(min(eyes, nose), gaps));
    }
    if (which == 3) { // the ball of fire
        const vec2 TONGUE = vec2(0.688, 0.725);
        vec2 from_ball = at + vec2(0.22, 0.40);
        float across = from_ball.x * TONGUE.y - from_ball.y * TONGUE.x;
        float ball = drop(vec2(across, dot(from_ball, TONGUE)), 0.45, 0.86);
        float lick = fract(0.955 * angle + 0.255);
        float flames = max(away - 0.76 - 0.16 * lick, 0.68 - length(at + vec2(0.20, -0.13)));
        return min(ball, max(flames, -0.35 - at.x));
    }
    // the tree
    vec2 from_crown = vec2(at.x, (at.y - 0.20) / 0.76);
    float leaves = 0.10 * abs(sin(4.5 * atan(from_crown.y, from_crown.x) + 0.3));
    float foot = at.y + 0.45;
    float trunk = max(abs(at.x) - 0.14 - 2.2 * foot * foot, abs(foot) - 0.38);
    return min(0.8 * (length(from_crown) - 0.76 - leaves), trunk);
}

// With the lamp above the card, they run from blue at the top to red at the bottom.
vec3 streaks(Spot spot, vec2 lean) {
    vec3 facing = leaning(spot, lean);
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        Lamp lamp = lamp(i, hand);
        vec3 both = normalize(lamp.at - spot.place) + spot.to_eye;
        both -= facing * dot(both, facing);
        float off = dot(both, spot.right);
        float hue = min(0.30 + 0.80 * abs(dot(both, spot.up)), 1.0);
        vec3 colours = 0.5 + 0.5 * cos(6.2832 * (hue + vec3(0.0, 0.33, 0.67)));
        total += lamp.colour * lamp.colour * colours * colours
            * (exp(-1500.0 * off * off) + 0.06 * exp(-70.0 * off * off));
    }
    return total;
}

vec4 coating(Spot spot, vec3 printed) {
    // The rings stand in columns, every second one half a step lower. They are at the same place
    // on all cards, measured from scans. The last column is a little closer than the others.
    const float RING = 0.0369;
    const vec2 STEP = vec2(0.0757, 0.07236);
    vec2 grid = (spot.at - vec2(0.0054, -0.0024)) / STEP;
    float u = floor(0.5 * (grid.x + grid.y) + 0.5);
    float v = floor(0.5 * (grid.x - grid.y) + 0.5);
    vec2 at = (grid - vec2(u + v, u - v)) * STEP / RING;
    if (u + v > 3.5) at.x += 0.17;
    int which = (int(v + 23.0) - 2 * (int(u + v + 20.0) % 2)) % 5;

    // The edges of a ring and of what is in it slope down to the smooth parts.
    const float SIZE = 0.90;
    const float NEAR = 0.03;
    float away = SIZE * symbol(at / SIZE, which);
    vec2 slope = vec2(
        SIZE * symbol((at + vec2(NEAR, 0.0)) / SIZE, which) - away,
        SIZE * symbol((at + vec2(0.0, NEAR)) / SIZE, which) - away
    ) / NEAR;
    float pixel = dot_size / height / RING;
    float line = max(0.05, 0.6 * pixel);
    float from_ring = length(at) - 1.0;
    float edge = exp(-away * away / (line * line));
    float ring = exp(-from_ring * from_ring / (line * line));
    slope = (edge * slope + ring * sign(from_ring) * at) * 0.05 / line;
    float smooth_ = max(clamp(0.5 - away / pixel, 0.0, 1.0), max(edge, ring)) * visible(280.0);

    vec2 lean = vec2(0.07, 0.04) * spot.at;
    float brushed = 1.0 + 0.4 * (noise(spot.at * vec2(9.0, 420.0), 1u) - 0.5) * visible(420.0);
    vec3 satin = shine(spot, lean, 0.30) * brushed;
    vec3 mirror = 1.6 * shine(spot, lean + 0.16 * slope, 0.07);
    vec3 clear = through(printed);
    vec3 light = mix(satin, mirror, smooth_) * (0.31 + 0.7 * clear);
    light += 2.4 * streaks(spot, lean + 0.06 * slope) * brushed * (0.05 + 0.9 * clear);
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    return vec4(light, 1.0 - 0.28 * smoothstep(0.05, 0.8, bright));
}
