out vec2 v_at;     // the point of the foil, as if the pack were flat
out vec3 v_place;  // the same point in the world
out float v_angle; // how far the foil is turned over there

void main() {
    // One long ribbon that covers a grid row by row. Every row repeats its first and its last
    // corner, which gives triangles without an area to get to the next one.
    int per_row = 2 * int(grid.x) + 4;
    int row = gl_VertexID / per_row;
    int corner = clamp(gl_VertexID % per_row - 1, 0, per_row - 3);
    vec2 cell = vec2(corner >> 1, row + (corner & 1)) / grid;

    vec3 own = vec3(0.0);
    v_angle = 0.0;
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
            vec2 at = vec2(mix(front.x + 0.04, end, cell.y), mix(0.5, TEAR_AT - 0.012, cell.x));
            float gone = dot(front - at, PULL);
            vec3 bent = gone > 0.0 ? bend(gone) : vec3(gone, 0.0, 0.0);
            own.xy = front + ACROSS * dot(at - front, ACROSS) - PULL * bent.x;
            own.x *= toward;
            v_at = vec2(toward * at.x, at.y);
            own.z = bent.y + swell(v_at) * (1.0 - smoothstep(0.0, 0.05, gone));
            v_angle = bent.z;
        } else {
            v_at.y = piece == FRONT ? 0.5 - cell.y : TEAR_AT + 0.045 - 0.13 * cell.y;
            // Close together where it is round, at the sides.
            float across = 0.5 - 0.5 * cos(3.14159265 * cell.x);
            vec2 ends = sides_at(v_at.y);
            v_at.x = mix(ends.x, ends.y, across);
            if (cell.x == 0.0) v_at.x -= MARGIN;
            if (cell.x == 1.0) v_at.x += MARGIN;
            own = vec3(v_at, 0.0);
            float open = gape(v_at.x) * (1.0 - smoothstep(0.0, 0.14, TEAR_AT - v_at.y));
            if (piece == FRONT) {
                own.z = swell(v_at);
                own.y -= 0.026 * open;
            } else {
                own.z = -0.6 * THICK * open;
            }
        }
        v_place = center + height * (turn * own);
    }
    float nearer = 1.0 - v_place.z / (EYE * window.y);
    gl_Position = vec4(2.0 * v_place.xy / window, 0.0, nearer);
}
