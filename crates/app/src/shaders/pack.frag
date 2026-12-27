uniform sampler2D picture;
in vec2 v_at;
in vec3 v_place;
in float v_angle;
out vec4 result;

// How much of a pixel lies inside, given how far its middle is outside.
float covered(float distance) {
    return clamp(0.5 - distance / max(fwidth(distance), 1e-6), 0.0, 1.0);
}

// The lamps as they show in a surface that spreads reflections by `blur`, in radians.
vec3 shine(vec3 place, vec3 mirrored, float blur, float crisp) {
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        Lamp lamp = lamp(i, hand);
        vec3 way = lamp.at - place;
        float distance = length(way);
        float wide = length(vec2(lamp.size / distance, blur));
        float off = length(mirrored - way / distance) / wide;
        // A larger spot of light is a dimmer one.
        float dimmer = lamp.size / distance / wide;
        total += lamp.colour * exp(-pow(off, crisp)) * dimmer;
    }
    return total;
}

// Bright within `reach` of the middle and dark outside. Blurred, it gets wider and dimmer.
float band(float off, float reach, float blur) {
    float inside = 1.0 - smoothstep(reach - blur, reach + blur, abs(off));
    return inside * reach / (reach + 0.5 * blur);
}

// Foil is a mirror, and lamps alone make no room: there are tall windows to both sides, and
// one above. In whatever is round they turn into long streaks.
float windows(vec3 mirrored, float blur) {
    float left = band(mirrored.x + 0.52, 0.07, blur) * band(mirrored.y - 0.05, 0.75, 0.2);
    float right = band(mirrored.x - 0.62, 0.05, blur) * band(mirrored.y - 0.05, 0.75, 0.2);
    float above = band(mirrored.y - 0.60, 0.06, blur) * band(mirrored.x, 0.42, 0.2);
    return left + 0.7 * right + 0.8 * above;
}

// Folds that fan out over `turns` from a point that is `far` away.
float fan(float turns, float far, float reach, uint salt) {
    return far * exp(-far / reach) * noise(vec2(turns, 5.0 * far + seed), salt);
}

// Folds too fine for the grid, as a height on top of its overall shape.
float folds(vec2 at) {
    vec2 ends = sides_at(at.y);
    float side = max(min(at.x - ends.x, ends.y - at.x), 0.0);
    float end = max(0.5 - FLAT_END - abs(at.y), 0.0);
    // It is never quite even.
    float result = 0.006 * noise(mat2(0.92, 0.39, -0.39, 0.92) * at * vec2(6.0, 4.0) + seed, 40u);
    // Dents along the sides.
    if (side < 0.2) {
        float near = (1.0 - smoothstep(0.12, 0.2, side)) * exp(-side / 0.06);
        result += 0.007 * near * noise(vec2(9.0 * side, 15.0 * at.y + seed), 30u);
    }
    // Gathers next to the flat ends, and in the corners it has to fold.
    if (end > 0.0 && end < 0.25) {
        float near = smoothstep(0.0, 0.02, end) * (1.0 - smoothstep(0.15, 0.25, end));
        near *= exp(-end / 0.055);
        float across = 30.0 * at.x + 2.2 * sin(11.0 * at.x + seed);
        result += 0.0048 * near * noise(vec2(across, 3.0 * end + seed), 20u);
        float far = length(vec2(side, end));
        uint corner = (at.x < 0.0 ? 1u : 2u) + (at.y < 0.0 ? 4u : 0u);
        float turns = 5.5 * atan(end, side + 0.01);
        float inner = smoothstep(0.0, 0.02, end) * (1.0 - smoothstep(0.12, 0.24, far));
        result += 0.13 * inner * fan(turns, far, 0.07, 10u + corner);
    }
    // The pull creases it where it is about to tear.
    vec2 off = vec2(toward * at.x, at.y) - tear_front();
    float far = length(off);
    if (tear > 0.0 && far < 0.15) {
        float turns = 3.5 * atan(off.x, -off.y);
        result += 0.22 * (1.0 - smoothstep(0.08, 0.15, far)) * fan(turns, far, 0.035, 41u);
    }
    // Without the cards it creases like any empty bag.
    float empty = limp(at.y);
    if (empty > 0.0) {
        vec2 askew = mat2(0.80, 0.60, -0.60, 0.80) * at;
        result += 0.020 * empty * abs(noise(askew * vec2(7.0, 4.0) + seed, 42u) - 0.5);
        result += 0.010 * empty * abs(noise(askew * vec2(10.0, 17.0) + seed, 43u) - 0.5);
    }
    return result;
}

// Where it tears: in soft curves with a nick here and there.
float torn_edge(float x) {
    return TEAR_AT
        + 0.014 * (noise(vec2(9.0 * x, seed), 50u) - 0.5)
        + 0.007 * abs(noise(vec2(33.0 * x, seed), 51u) - 0.5)
        + 0.002 * (noise(vec2(150.0 * x, seed), 52u) - 0.5);
}

// How much of the main lamp the torn strip takes away from a point near the pack.
float strip_shadow(vec3 point) {
    if (tear <= 0.0 || tear >= 1.0) return 0.0;
    vec3 from = (point - center) * turn / height;
    vec3 way = (MAIN_LAMP * window.y - center) * turn / height - from;
    from.x *= toward;
    way.x *= toward;
    // As if it went straight from where it leaves the pack to its loose end.
    vec2 front = tear_front();
    vec2 ends = sides_at(TEAR_AT) * toward;
    vec2 loose = vec2(min(ends.x, ends.y), TEAR_AT);
    float run = max(dot(front - loose, PULL), 1e-3);
    vec2 end = bend(run).xy;
    vec3 along = vec3(-PULL * end.x, end.y);
    vec3 facing = cross(along, vec3(ACROSS, 0.0));
    float slant = dot(way, facing);
    float t = dot(vec3(front, 0.0) - from, facing) / (abs(slant) < 1e-5 ? 1e-5 : slant);
    if (t <= 0.0 || t >= 1.0) return 0.0;
    vec3 hit = from + way * t - vec3(front, 0.0);
    float gone = dot(hit, along) / dot(along, along) * run;
    vec2 at = front - PULL * gone + ACROSS * dot(hit.xy, ACROSS);
    float soft = 0.004 + 0.5 * MAIN_LAMP_SIZE * window.y / height * t;
    float top = 0.49;
    vec2 past = vec2(max(loose.x - at.x, -gone), max(TEAR_AT - at.y, at.y - top));
    float away = length(max(past, 0.0)) + min(max(past.x, past.y), 0.0);
    // Shortly before it comes off, its shadow has left the pack.
    return (1.0 - smoothstep(-soft, soft, away)) * (1.0 - smoothstep(0.85, 1.0, tear));
}

// How far a point of its middle layer is outside the pack.
float outside_pack(vec2 at) {
    vec2 ends = sides_at(at.y);
    float torn = tear > 0.0 ? smoothstep(-0.02, 0.02, tear_front().x - toward * at.x) : 0.0;
    float top = mix(0.488, TEAR_AT, torn);
    vec2 past = vec2(max(ends.x - at.x, at.x - ends.y), max(at.y - top, -0.488 - at.y));
    return length(max(past, 0.0)) + min(max(past.x, past.y), 0.0);
}

// How dark the mat is under the pack.
float shadow(vec3 at) {
    vec3 facing = turn[2];
    float result = 0.5 * strip_shadow(at);
    // From the lamp, and from the light that comes from everywhere above.
    for (int i = 0; i < 2; i++) {
        vec3 way = i == 0 ? MAIN_LAMP * window.y - at : vec3(0.0, 0.0, 4.0 * window.y);
        float size = i == 0 ? MAIN_LAMP_SIZE * window.y * 0.7 : 1.6 * window.y;
        float slant = dot(facing, way);
        slant = abs(slant) < 1e-3 ? 1e-3 : slant;
        float t = dot(facing, center - at) / slant;
        if (t <= 0.0 || t >= 0.9) continue;
        vec2 hit = ((at + way * t - center) * turn).xy / height;
        float soft = (size * t / (1.0 - t) + 1.2) / height;
        soft /= max(abs(slant) / length(way), 0.3);
        float inside = 1.0 - smoothstep(-soft, soft, outside_pack(hit));
        result = 1.0 - (1.0 - result) * (1.0 - inside * (i == 0 ? 0.50 : 0.38));
    }
    return result;
}

// Printed or bare foil in the light, `lamps` of which gets here. It spreads reflections by
// `blur`, in radians.
vec3 foil(vec3 printed, float silver, vec3 facing, float lamps, float blur) {
    vec3 place = v_place / window.y;
    vec3 to_eye = normalize(vec3(0.0, 0.0, EYE) - place);
    vec3 mirrored = reflect(-to_eye, facing);
    vec3 above = normalize(MAIN_LAMP - place);
    float shade = clamp(dot(facing, above) / above.z, 0.25, 1.25);
    vec3 colour = printed * mix(1.0, shade, 0.30 + 0.35 * lit);
    // Bare foil has no colour of its own: it is as light or dark as what it mirrors, which is
    // the room and below that the mat.
    float sky = 0.25 + 0.80 * smoothstep(-0.55, 0.75, dot(mirrored.xy, vec2(-0.54, 0.84)));
    vec3 around = mix(vec3(0.24, 0.32, 0.30), vec3(sky), smoothstep(-0.30, 0.40, mirrored.z));
    colour *= mix(vec3(1.0), around, silver);
    colour *= 0.45 + 0.55 * lamps;
    vec3 ink = 0.05 + 0.95 * pow(printed, vec3(0.75));
    vec3 light = shine(place, mirrored, blur, 4.0) + 1.1 * windows(mirrored, blur);
    light *= (0.12 + 0.60 * ink) * (1.0 - 0.5 * silver);
    light += shine(place, mirrored, 0.35, 2.0) * 0.20 * ink;
    light *= mix(0.30, 1.0, lit) * lamps;
    // Bright light never quite reaches white, so colours survive in it.
    return colour + (1.0 - colour) * (1.0 - exp(-light));
}

vec3 leaning(vec3 right, vec3 up, vec3 facing, vec2 lean) {
    return normalize(turn * (facing + lean.x * right + lean.y * up));
}

const vec3 SILVER = vec3(0.50, 0.52, 0.55);

vec4 front_or_strip() {
    vec2 at = v_at;
    vec2 on_picture = vec2(at.x / WIDTH + 0.5, 0.5 - at.y);
    vec4 texel = texture(picture, on_picture, -0.6);
    vec3 stored = texel.rgb / max(texel.a, 0.004);
    float alpha = texel.a;

    // The ridges of the crimp are painted, so their light and dark tells how they lean.
    vec4 around = textureLod(picture, on_picture, 4.5);
    const vec3 EVEN = vec3(0.33);
    vec4 near = texture(picture, on_picture, 0.4);
    float bright = dot(near.rgb / max(near.a, 0.02), EVEN);
    float usual = dot(around.rgb / max(around.a, 0.02), EVEN);
    float pressed = smoothstep(0.5 - FLAT_END - 0.03, 0.5 - FLAT_END, abs(at.y));
    float relief = (usual - bright) / (usual + 0.15);
    // Faintly painted ridges are pressed almost as deep as the others.
    float ridge = clamp(0.6 * relief / sqrt(abs(relief) + 0.005), -0.3, 0.3) * pressed;
    // Where they are narrower than a few dots of the screen, they would only flicker.
    const float RIDGE = 0.0086;
    ridge *= smoothstep(2.0, 4.0, RIDGE / max(fwidth(at.x), 1e-6));

    vec2 front = tear_front();
    float gone = dot(front - vec2(toward * at.x, at.y), PULL);
    bool torn = tear > 0.0 && (piece == STRIP || gone > 0.0);
    float past_edge = at.y - TEAR_AT;
    if (torn && abs(past_edge) < 0.02) past_edge = at.y - torn_edge(at.x);
    vec3 right = vec3(1.0, 0.0, 0.0);
    vec3 up = vec3(0.0, 1.0, 0.0);
    vec3 facing = vec3(0.0, 0.0, 1.0);
    float inside = 0.0;
    vec2 lean;
    if (piece == STRIP) {
        alpha *= covered(-past_edge) * step(-0.002, gone);
        // The same directions on the bent strip.
        vec3 pull = vec3(PULL * cos(v_angle), -sin(v_angle));
        right = pull * PULL.x + vec3(ACROSS * ACROSS.x, 0.0);
        up = pull * PULL.y + vec3(ACROSS * ACROSS.y, 0.0);
        facing = vec3(PULL * sin(v_angle), cos(v_angle));
        right.yz *= toward;
        up.x *= toward;
        facing.x *= toward;
        vec3 to_eye = vec3(0.0, 0.0, EYE * window.y) - v_place;
        float seen = dot(turn * facing, normalize(to_eye));
        // It gets out of sight where it turns over.
        alpha *= clamp(0.6 * abs(seen) / max(fwidth(seen), 1e-6), 0.0, 1.0);
        inside = seen < 0.0 ? 1.0 : 0.0;
        lean = 0.012 * noise_slope(at * vec2(16.0, 9.0) + seed, 60u);
    } else {
        float kept = covered(past_edge);
        if (torn) alpha *= kept;
        const vec2 STEP = vec2(0.0015, 0.0);
        float here = swell(at) + folds(at);
        lean = -vec2(
            swell(at + STEP.xy) + folds(at + STEP.xy) - here,
            swell(at + STEP.yx) + folds(at + STEP.yx) - here
        ) / STEP.x;
    }
    lean.x += (inside > 0.5 ? 1.6 : 0.7) * ridge;
    vec3 normal = leaning(right, up, facing, lean);
    vec3 printed = to_light(stored);
    float white = min(printed.r, min(printed.g, printed.b));
    float silver = smoothstep(0.30, 0.70, white) * pressed * 0.6;
    // Pure white would leave no room for the light on the ridges.
    printed *= 1.0 - 0.25 * smoothstep(0.55, 0.80, white) * pressed;
    if (inside > 0.5) {
        normal = -normal;
        printed = SILVER;
        silver = 1.0;
    }
    // Along the tear, the print is gone and the foil shows.
    if (torn && abs(past_edge) < 0.01) {
        float width = 0.0012 + 0.0040 * noise(vec2(33.0 * at.x, 7.0), 53u) * noise(vec2(110.0 * at.x, 3.0), 54u);
        float raw = 1.0 - smoothstep(0.6 * width, width, abs(past_edge));
        printed = mix(printed, vec3(0.85), raw);
        silver *= 1.0 - raw;
    }
    float lamps = piece == FRONT ? 1.0 - 0.8 * strip_shadow(v_place) : 1.0;
    // The ridges are too fine to mirror anything clearly.
    float blur = mix(0.03, 0.13, pressed);
    vec4 painted = vec4(to_stored(foil(printed, silver, normal, lamps, blur)), 1.0) * alpha;
    // Little light gets to the cards right behind its edge.
    if (torn && piece == FRONT && past_edge > 0.0) {
        vec2 ends = sides_at(TEAR_AT);
        float within = smoothstep(0.0, 0.02, min(at.x - ends.x, ends.y - at.x));
        painted.a += (1.0 - painted.a) * 0.42 * within * exp(-past_edge / 0.009);
    }
    return painted;
}

// The back of the pouch, seen from inside where its mouth is open.
vec4 mouth() {
    vec2 at = v_at;
    vec2 ends = sides_at(at.y);
    float open = gape(at.x);
    float edge = torn_edge(at.x + 0.37) + 0.028 * open;
    float alpha = covered(at.y - edge) * covered(ends.x - at.x) * covered(at.x - ends.y);
    vec2 lean = 0.16 * noise_slope(vec2(15.0 * at.x + 2.0 * at.y, 4.0 * at.y) + seed, 61u);
    vec3 normal = leaning(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0), lean);
    float raw = 1.0 - smoothstep(0.0012, 0.0024, edge - at.y);
    vec3 printed = mix(SILVER, vec3(0.92), raw);
    // Little light gets in there.
    float depth = smoothstep(-0.030, 0.026, at.y - TEAR_AT);
    vec3 colour = foil(printed, 1.0 - raw, normal, depth, 0.05) * mix(0.15, 1.0, depth);
    return vec4(to_stored(colour), 1.0) * alpha;
}

void main() {
    vec4 painted;
    if (piece == SHADOW) painted = vec4(0.0, 0.0, 0.0, shadow(v_place));
    else if (piece == INSIDE) painted = mouth();
    else painted = front_or_strip();
    result = painted * opacity;
}
