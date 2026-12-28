// What everything lit has in common. Goes in front of the other shaders.
//
// The world is measured in points like the window, but from its middle, with y pointing up
// and z towards the eye. The mat is at z = 0. "Heights" are heights of the window.

// Colours are added up in proportion to the light they stand for, not as they are stored.
vec3 to_light(vec3 stored) {
    return pow(max(stored, 0.0), vec3(2.2));
}

vec3 to_stored(vec3 light) {
    return pow(clamp(light, 0.0, 1.0), vec3(1.0 / 2.2));
}

vec2 turned(vec2 at, float angle) {
    return vec2(cos(angle) * at.x + sin(angle) * at.y, cos(angle) * at.y - sin(angle) * at.x);
}

// Same input, same output, but no pattern to be seen.
uint scramble(uint bits) {
    bits ^= bits >> 16u;
    bits *= 0x85ebca6bu;
    bits ^= bits >> 13u;
    bits *= 0xc2b2ae35u;
    return bits ^ (bits >> 16u);
}

// From 0 to 1, a different one for every cell of a grid.
float random(vec2 cell, uint salt) {
    ivec2 at = ivec2(floor(cell));
    uint bits = scramble(uint(at.x) * 0x9e3779b9u ^ scramble(uint(at.y) + salt * 0x7f4a7c15u));
    return float(bits >> 8u) / 16777215.0;
}

vec2 random2(vec2 cell, uint salt) {
    return vec2(random(cell, salt), random(cell, salt + 101u));
}

// Smooth hills and valleys from 0 to 1, about one per unit.
float noise(vec2 at, uint salt) {
    vec2 cell = floor(at);
    vec2 in_cell = at - cell;
    vec2 blend = in_cell * in_cell * (3.0 - 2.0 * in_cell);
    float low = mix(random(cell, salt), random(cell + vec2(1.0, 0.0), salt), blend.x);
    float high = mix(random(cell + vec2(0.0, 1.0), salt), random(cell + 1.0, salt), blend.x);
    return mix(low, high, blend.y);
}

// How steeply those hills rise.
vec2 noise_slope(vec2 at, uint salt) {
    const vec2 STEP = vec2(0.05, 0.0);
    return vec2(
        noise(at + STEP.xy, salt) - noise(at - STEP.xy, salt),
        noise(at + STEP.yx, salt) - noise(at - STEP.yx, salt)
    ) / (2.0 * STEP.x);
}

// The colour of light with a wavelength in micrometres. Black where eyes see nothing.
vec3 spectrum(float wavelength) {
    vec3 off = (wavelength - vec3(0.612, 0.546, 0.456)) / vec3(0.050, 0.044, 0.034);
    float violet = (wavelength - 0.415) / 0.024;
    return exp(-off * off) + vec3(0.30, 0.0, 0.0) * exp(-violet * violet);
}

struct Lamp {
    vec3 at; // in heights
    vec3 colour;
    float size;
};

const int LAMPS = 4;

// The first is the one that casts shadows, the last the one that follows the player's hand.
Lamp lamp(int i, vec4 hand) {
    if (i == 0) return Lamp(MAIN_LAMP, vec3(1.00, 0.96, 0.90), MAIN_LAMP_SIZE);
    if (i == 1) return Lamp(vec3(0.92, 0.30, 1.05), vec3(0.74, 0.87, 1.00) * 0.70, 0.20);
    if (i == 2) return Lamp(vec3(0.10, -1.05, 1.00), vec3(1.00, 0.82, 0.62) * 0.50, 0.20);
    return Lamp(hand.xyz, vec3(1.0, 0.98, 0.94) * hand.w, 0.07);
}

// The hand is often away, on a phone most of the time, and its lamp is not worth any work then.
bool is_off(int i, vec4 hand) {
    return i == LAMPS - 1 && hand.w <= 0.0;
}

// How far a point is outside a rounded rectangle. Negative inside.
float outside(vec2 at, vec2 half_size, float radius) {
    vec2 past = abs(at) - half_size + radius;
    return length(max(past, 0.0)) + min(max(past.x, past.y), 0.0) - radius;
}

// A piece of a surface that is cut up by straight lines at random, like broken glass.
struct Shard {
    vec2 cell;  // different for every piece, to look up what is random about it
    float edge; // how far away the nearest edge is; pieces measure about 1 across
};

Shard shard(vec2 at, uint salt) {
    vec2 home = floor(at);
    vec2 to_nearest = vec2(9.0);
    vec2 nearest = home;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 cell = home + vec2(x, y);
            vec2 way = cell + random2(cell, salt) - at;
            if (dot(way, way) < dot(to_nearest, to_nearest)) {
                to_nearest = way;
                nearest = cell;
            }
        }
    }
    float edge = 9.0;
    for (int y = -2; y <= 2; y++) {
        for (int x = -2; x <= 2; x++) {
            vec2 cell = nearest + vec2(x, y);
            vec2 way = cell + random2(cell, salt) - at;
            vec2 between = way - to_nearest;
            if (dot(between, between) > 1e-4) {
                edge = min(edge, dot(0.5 * (way + to_nearest), normalize(between)));
            }
        }
    }
    return Shard(nearest, edge);
}
