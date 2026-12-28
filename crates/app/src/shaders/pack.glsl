// A booster pack: a pouch of film around a stack of cards, pressed flat at both ends.
//
// Lengths on the pack are measured in its height, from its middle, with x to the right and
// y up. Its front and its back meet at z = 0.

// What the app says about it. Both shaders need it.
layout(std140) uniform Pack {
    vec4 area;      // the part of the window its shadow falls on: left, top, right, bottom
    vec2 window;    // in points, like the area
    float dot_size; // of the screen, in points
    float time;
    mat3 turn;      // from the pack's own directions to those of the world
    vec3 center;
    float height;
    vec4 hand;      // the lamp there: where it is, in heights, and how bright
    float opacity;
    float lit;      // 0 when it lies there untouched, 1 in the hand
    float seed;
    float tear;     // how far it is torn along the top, from 0 to 1
    vec2 grid;      // how many cells the piece that is painted has across and down
    float piece;
    float toward;   // the way it tears: 1 to the right, -1 to the left
    float pulled;   // how far the cards have come out of it, in heights
    float flown;    // how far the strip has flown away, from 0 to 1
    float bare;     // how far in from the ends there is no ink on the film, in heights
    vec4 sides[SIDES / 2]; // where the picture begins and ends, two rows in each, from the top
};

const float SHADOW = 0.0;
const float INSIDE = 1.0;
const float FRONT = 2.0;
const float STRIP = 3.0;

const float TEAR_AT = 0.5 - TEAR;
const float FLAT_END = 0.085; // how much is pressed flat at either end
// The film lies on the stack of cards from here to there, and falls off to the ends and sides.
const float STACK_TOP = 0.338;
const float STACK_END = -0.352;
const float STACK_SIDE = 0.042; // how far it is from there to the side of the pack
// The strip along the top is pulled this way, a little upwards.
const vec2 PULL = vec2(0.975, 0.222);
const vec2 ACROSS = vec2(-0.222, 0.975);

// Where the pack begins and ends at this height.
vec2 sides_at(float y) {
    float row = clamp((0.5 - y) * float(SIDES) - 0.5, 0.0, float(SIDES - 1));
    int above = int(row);
    int below = min(above + 1, SIDES - 1);
    vec4 one = sides[above >> 1];
    vec4 other = sides[below >> 1];
    return mix(
        (above & 1) == 0 ? one.xy : one.zw,
        (below & 1) == 0 ? other.xy : other.zw,
        row - float(above)
    );
}

// Up to where it is torn, counted the way it tears.
vec2 tear_front() {
    vec2 ends = sides_at(TEAR_AT) * toward;
    // A little further than the other side, as the strip comes off at an angle.
    return vec2(mix(min(ends.x, ends.y), max(ends.x, ends.y) + 0.045, tear), TEAR_AT);
}

// How far the front and the back have come apart where it is torn, from 0 to 1.
float gape(float x) {
    vec2 ends = sides_at(TEAR_AT);
    float middle = (2.0 * x - ends.x - ends.y) / (ends.y - ends.x);
    float lens = max(1.0 - middle * middle, 0.0);
    return tear > 0.0 ? smoothstep(0.0, 0.22, tear_front().x - toward * x) * lens : 0.0;
}

// How empty it is at this height, from 0 to 1, now that the cards are on their way out.
float limp(float y) {
    float below = 1.0 - smoothstep(-0.15, 0.03, y - CARDS_END - pulled);
    return below * smoothstep(0.0, 0.08, pulled);
}

// Crumpled film is made of triangles with sharp folds between them. Each is pulled up or down at
// its corners and a little bent, so light runs out softly on one side of a fold and starts at once
// on the other. They measure about 1 here, and the folds are this `wide`. Tells how steeply it
// rises to the right and up, and how high it is.
vec3 facets(vec2 at, float wide, uint salt) {
    // Every square of a slanted grid holds two of them.
    const float SLANT = 0.3660254;
    const float LEVEL = 0.45; // how steep a corner still is at the far side, next to its tip
    vec2 slanted = at + (at.x + at.y) * SLANT;
    vec2 cell = floor(slanted);
    vec2 in_cell = slanted - cell;
    vec2 way = in_cell.x > in_cell.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    float near = min(in_cell.x, in_cell.y);
    float far = max(in_cell.x, in_cell.y);
    vec3 share = vec3(1.0 - far, far - near, near);
    vec3 tips = vec3(random(cell, salt), random(cell + way, salt), random(cell + 1.0, salt)) - 0.5;
    float high = dot(tips, share * mix(share, vec3(1.0), LEVEL));
    tips *= mix(2.0 * share, vec3(1.0), LEVEL);
    vec2 slope = way * (tips.y - tips.x) + way.yx * (tips.z - tips.y);
    // The three next to it take over half of it at the folds.
    vec3 others = vec3(
        random(cell + way + 1.0, salt), random(cell + way.yx, salt), random(cell - way.yx, salt)
    );
    others = LEVEL * (others - 0.5);
    vec3 over = 0.5 - 0.5 * smoothstep(0.0, 1.0, share * 0.707 / wide);
    vec2 result = slope;
    result += over.x * (way.yx * (tips.z - tips.y) + way * (others.x - tips.z) - slope);
    result += over.y * (way.yx * (others.y - tips.x) + way * (tips.z - others.y) - slope);
    result += over.z * (way.yx * (tips.x - others.z) + way * (tips.y - tips.x) - slope);
    return vec3(result + (result.x + result.y) * SLANT, high);
}

// Where the empty bag has folds, and how high it is there. They are few and large.
vec3 slumped(vec2 at) {
    vec2 askew = mat2(0.80, 0.60, -0.60, 0.80) * at;
    return facets(askew * vec2(5.2, 3.4) + seed, 0.03, 42u);
}

// The lower one of two slopes, with a ridge between them that is a little round.
float ridge_of(float one, float other, float round) {
    float near = max(round - abs(one - other), 0.0) / round;
    return min(one, other) - 0.25 * round * near * near;
}

// Film does not wave as cloth does. It folds along straight lines and stays flat in between.
// This is such a line seen from the side: how high it is, and how steeply it rises.
vec2 zigzag(float at, uint salt) {
    float before = floor(at);
    float low = random(vec2(before, 0.0), salt);
    float high = random(vec2(before + 1.0, 0.0), salt);
    return vec2(mix(low, high, at - before), high - low);
}

// How far the front stands out here. The stack inside is hard and flat, and the film is tight.
float swell(vec2 at) {
    vec2 ends = sides_at(at.y);
    // It is not equally tight all the way down.
    float slack = 0.75 + 0.6 * zigzag(7.0 * at.y + seed, at.x < 0.0 ? 1u : 2u).x;
    float side = min(at.x - ends.x, ends.y - at.x) / (STACK_SIDE * slack);
    side = 1.0 - clamp(side, 0.0, 1.0);
    side = 1.0 - side * side * side;
    float run = 0.5 - FLAT_END - (at.y > 0.0 ? STACK_TOP : -STACK_END);
    float end = max((0.5 - FLAT_END - abs(at.y)) / run, 0.0);
    // Film does not bend in a sharp line where it leaves the flat end.
    end = ridge_of(1.06 * end * end / (end + 0.06), 1.0, 0.25);
    // Without the strip, nothing holds the front down any more.
    float loose = gape(at.x) * (1.0 - smoothstep(0.0, 0.10, TEAR_AT - at.y));
    end = mix(end, 1.0, 0.8 * loose);
    return THICK * max(ridge_of(side, end, 0.2), 0.0) * (1.0 - 0.75 * limp(at.y));
}

// How the strip lies after it has left the pack, this far along it: how far it gets, how high it
// is, by what angle it has turned over, and how far it has twisted. `sprung` is how far it has
// jumped back to its own shape, from 0 to 1.
vec4 bend(float run, float sprung) {
    const float TIGHT = 0.034;
    // It gives way in small jerks, from fold to fold.
    float over = 2.25 + 0.30 * tear + 0.22 * (zigzag(9.0 * tear + seed, 3u).x - 0.5);
    over = mix(over, 0.9, sprung);
    float curl = mix(2.4, 5.0, sprung); // how fast it goes on turning after that
    float angle = min(run / TIGHT, over);
    vec2 place = TIGHT * vec2(sin(angle), 1.0 - cos(angle));
    float rest = max(run - TIGHT * over, 0.0);
    angle += curl * rest;
    place += vec2(sin(angle) - sin(angle - curl * rest), cos(angle - curl * rest) - cos(angle)) / curl;
    float twist = 1.1 * rest * (0.4 + zigzag(5.0 * tear + seed, 4u).x) * (1.0 + 1.5 * sprung);
    return vec4(place, angle, twist);
}

// How far it has jumped back since it came loose. It swings a few times.
float sprung_back() {
    return 1.0 - exp(-5.0 * flown) * cos(21.0 * flown);
}

// Which way the pack's right, its up and its front point where the strip is bent like that.
mat3 bent_frame(float angle, float twist) {
    vec3 pull = vec3(PULL * cos(angle), -sin(angle));
    vec3 facing = vec3(PULL * sin(angle), cos(angle));
    vec3 across = cos(twist) * vec3(ACROSS, 0.0) + sin(twist) * facing;
    facing = cross(pull, across);
    return mat3(
        pull * PULL.x + across * ACROSS.x,
        pull * PULL.y + across * ACROSS.y,
        facing
    );
}

// Dents and folds in the strip, as in crumpled film.
vec3 crumple(vec2 at, float wide) {
    vec2 askew = mat2(0.94, 0.34, -0.34, 0.94) * at;
    return facets(askew * vec2(15.0, 11.0) + seed, wide, 60u);
}
