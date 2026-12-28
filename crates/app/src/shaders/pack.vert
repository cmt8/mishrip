out vec2 v_at;    // the point of the film, as if the pack were flat
out vec3 v_place; // the same point in the world
out vec2 v_bent;  // how far the film is turned over there, and twisted

void main() {
    // One long ribbon that covers a grid row by row. Every row repeats its first and its last
    // corner, which gives triangles without an area to get to the next one.
    int per_row = 2 * int(grid.x) + 4;
    int row = gl_VertexID / per_row;
    int corner = clamp(gl_VertexID % per_row - 1, 0, per_row - 3);
    vec2 cell = vec2(corner >> 1, row + (corner & 1)) / grid;

    vec3 own = vec3(0.0);
    v_bent = vec2(0.0);
    if (piece == SHADOW) {
        vec2 at = mix(area.xy, area.zw, cell);
        v_at = vec2(0.0);
        v_place = vec3(at.x - 0.5 * window.x, 0.5 * window.y - at.y, 0.0);
    } else {
        // The picture ends a little earlier or later than the sides say, so there is a margin.
        const float MARGIN = 0.008;
        if (piece == STRIP) {
            vec2 front = tear_front();
            float end = min(toward * sides_at(0.45).x, toward * sides_at(0.45).y) - MARGIN;
            // Closer together towards the tear, where it is wavy.
            float down = cell.x * (1.6 - 0.6 * cell.x);
            vec2 at = vec2(mix(front.x + 0.04, end, cell.y), mix(0.5, TEAR_AT - 0.012, down));
            v_at = vec2(toward * at.x, at.y);
            float gone = dot(front - at, PULL);
            float free = smoothstep(0.02, 0.09, gone);
            float sprung = sprung_back();
            vec4 bent = gone > 0.0 ? bend(gone, sprung) : vec4(gone, 0.0, 0.0, 0.0);
            v_bent = bent.zw;
            mat3 frame = bent_frame(bent.z, bent.w);
            // Folds across it take it a little to one side, and make it narrower.
            float kinks = 8.0 * dot(at, PULL) + seed;
            float off = dot(at - front, ACROSS);
            off *= 1.0 - 0.16 * free * zigzag(kinks, 58u).x;
            off += 0.016 * free * (zigzag(kinks, 59u).x - 0.5);
            own = vec3(front - PULL * bent.x, bent.y) + frame * vec3(ACROSS, 0.0) * off;
            // Once it is loose, its middle flies on and its ends jump.
            vec2 jump = bend(0.28, 0.0).xy - bend(0.28, sprung).xy;
            own += vec3(-PULL * jump.x, jump.y);
            float close = exp(-max(at.y - TEAR_AT, 0.0) / 0.010);
            float wave = zigzag(38.0 * v_at.x + seed, 57u).x - 0.5;
            own += frame[2] * free * (0.020 * crumple(v_at, 0.1).z + 0.009 * close * wave);
            own.z += swell(v_at) * (1.0 - smoothstep(0.0, 0.05, gone));
            own.x *= toward;
        } else {
            v_at.y = piece == FRONT ? 0.5 - cell.y : TEAR_AT + 0.045 - 0.13 * cell.y;
            // Close together where it is round, at the sides.
            float across = 0.5 - 0.5 * cos(3.14159265 * cell.x);
            vec2 ends = sides_at(v_at.y);
            v_at.x = mix(ends.x, ends.y, across);
            if (cell.x == 0.0) v_at.x -= MARGIN;
            if (cell.x == 1.0) v_at.x += MARGIN;
            // Its outline is not straight any more when it is empty.
            float empty = limp(v_at.y);
            vec3 slump = slumped(v_at);
            own = vec3(v_at, 0.07 * empty * slump.z);
            own.x *= 1.0 - 0.13 * empty * zigzag(5.0 * v_at.y + seed, 44u).x;
            own.x += 0.035 * empty * (zigzag(3.7 * v_at.y + seed, 45u).x - 0.5);
            own.y += 0.030 * empty * (zigzag(4.3 * v_at.x + seed, 46u).x - 0.5);
            float open = gape(v_at.x) * (1.0 - smoothstep(0.0, 0.14, TEAR_AT - v_at.y));
            if (piece == FRONT) {
                own.z += swell(v_at);
                own.y -= 0.026 * open;
            } else {
                own.z -= 0.6 * THICK * open;
            }
        }
        v_place = center + height * (turn * own);
    }
    float nearer = 1.0 - v_place.z / (EYE * window.y);
    gl_Position = vec4(2.0 * v_place.xy / window, 0.0, nearer);
}
