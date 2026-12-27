// A booster pack: a pouch of foil around a stack of cards, pressed flat at both ends.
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
    vec4 sides[SIDES / 2]; // where the picture begins and ends, two rows in each, from the top
};

const float SHADOW = 0.0;
const float INSIDE = 1.0;
const float FRONT = 2.0;
const float STRIP = 3.0;

const float TEAR_AT = 0.5 - TEAR;
const float FLAT_END = 0.085; // how much is pressed flat at either end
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

// From 0 at the edge to 1 on top, first steep and then level.
float rounded(float share, float steepness) {
    return 1.0 - pow(1.0 - clamp(share, 0.0, 1.0), steepness);
}

// How empty it is at this height, from 0 to 1, now that the cards are on their way out.
float limp(float y) {
    float below = 1.0 - smoothstep(-0.15, 0.03, y - CARDS_END - pulled);
    return below * smoothstep(0.0, 0.08, pulled);
}

// How far the front stands out here.
float swell(vec2 at) {
    vec2 ends = sides_at(at.y);
    // The stack inside does not fill it evenly.
    float width = 0.055 + 0.050 * noise(vec2(at.x < 0.0 ? 0.0 : 7.0, 6.5 * at.y + seed), 1u);
    float side = rounded(min(at.x - ends.x, ends.y - at.x) / width, 2.0);
    float end = max((0.5 - FLAT_END - abs(at.y)) / 0.13, 0.0);
    // Foil does not bend in a sharp line where it leaves the flat end.
    end = rounded(1.08 * end * end / (end + 0.08), 2.0);
    // Without the strip, nothing holds the front down any more.
    float loose = gape(at.x) * (1.0 - smoothstep(0.0, 0.16, TEAR_AT - at.y));
    return THICK * side * mix(end, 1.0, 0.75 * loose) * (1.0 - 0.75 * limp(at.y));
}

// How the strip bends after it has left the pack: how far it gets and how high it is after
// this length, and by what angle it has turned over.
vec3 bend(float run) {
    const float TIGHT = 0.045;
    const float WIDE = 0.50;
    const float TURN = 2.35;
    float angle = min(run / TIGHT, TURN);
    vec2 place = TIGHT * vec2(sin(angle), 1.0 - cos(angle));
    float rest = run - TIGHT * TURN;
    if (rest > 0.0) {
        angle += rest / WIDE;
        place += WIDE * vec2(sin(angle) - sin(TURN), cos(TURN) - cos(angle));
    }
    return vec3(place, angle);
}
