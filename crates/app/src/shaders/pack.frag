uniform sampler2D picture;
in vec2 v_at;
in vec3 v_place;
in vec2 v_bent;
out vec4 result;

// How much of a pixel lies inside, given how far its middle is outside.
float covered(float distance) {
    return clamp(0.5 - distance / max(fwidth(distance), 1e-6), 0.0, 1.0);
}

// The lamps as they show in a surface that spreads reflections by `blur`, in radians.
vec3 shine(vec3 place, vec3 mirrored, float blur, float crisp) {
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        if (is_off(i, hand)) break;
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

// 1 between the two ends and 0 outside, with edges as soft as the reflection is blurred.
float between(float at, float from, float to, float blur) {
    return smoothstep(from - blur, from + blur, at) - smoothstep(to - blur, to + blur, at);
}

// Film is a mirror, and lamps alone make no room. This one is dim, with tall windows to both
// sides and one above. Their edges are hard: light right next to dark is what tells film from
// paper.
float windows(vec3 mirrored, float blur) {
    float x = mirrored.x;
    float y = mirrored.y;
    float left = between(x, -0.84, -0.70, blur) + between(x, -0.62, -0.46, blur);
    left *= between(y, -0.50, 0.75, blur) * (0.66 + 0.40 * y);
    float right = between(x, 0.48, 0.60, blur) + between(x, 0.70, 0.82, blur);
    right *= between(y, -0.60, 0.55, blur) * (0.70 + 0.30 * y);
    float above = between(y, 0.50, 0.68, blur) * between(x, -0.28, 0.55, blur);
    return left + 0.8 * right + 0.8 * above;
}

// How bright the rest of the room is.
float ceiling(vec3 mirrored) {
    return mix(0.10, 0.30, smoothstep(-0.7, 0.7, dot(mirrored.xy, vec2(-0.54, 0.84))));
}

// The film folds towards the point where it is being torn, which is this far `off`. The folds are
// long ahead of it, where all the pull is, and new ones come as it moves on.
vec2 pull_folds(vec2 off) {
    float far = length(off);
    if (far < 1e-5) return vec2(0.0);
    vec2 way = off / far;
    float ahead = smoothstep(-0.9, 0.5, way.x);
    float fade = 1.0 - far / mix(0.09, 0.21, ahead);
    if (fade <= 0.0) return vec2(0.0);
    float turns = 1.9 * atan(way.x, -way.y);
    turns += 0.35 * sin(2.1 * turns + 1.3 * seed);
    float wide = max(0.06, 1.9 * dot_size / height / far);
    vec3 fold = facets(vec2(turns, 11.0 * tear + 3.0 * far), min(wide, 0.5), 41u);
    vec2 aside = vec2(-way.y, way.x);
    return 0.9 * fade * fade * mix(0.5, 1.0, ahead) * (1.9 * fold.x * aside + fold.z * way);
}

// Folds too small for the grid, as slopes on top of its overall shape. `dot_` is the size of a dot
// of the screen on the pack.
vec2 folds(vec2 at, float dot_) {
    vec2 ends = sides_at(at.y);
    float side = max(min(at.x - ends.x, ends.y - at.x), 0.0);
    float end = max(0.5 - FLAT_END - abs(at.y), 0.0);
    float level = smoothstep(0.0, 0.012, end);
    // Even on the flat stack the film is never quite even.
    vec2 askew = mat2(0.92, 0.39, -0.39, 0.92) * at;
    vec2 result = vec2(0.0);
    if (level > 0.0) result += 0.030 * level * facets(askew * vec2(6.0, 4.0) + seed, 0.05, 40u).xy;
    // Nor are the ends, stiff as they are.
    if (level < 1.0) result += 0.11 * (1.0 - level) * facets(vec2(7.0, 3.0) * at + seed, 0.10, 44u).xy;
    // Where it falls off to the ends and the sides it is under tension, which folds it along the
    // way it is pulled.
    float run = 0.5 - FLAT_END - (at.y > 0.0 ? STACK_TOP : -STACK_END);
    float down = 1.0 - smoothstep(0.6 * run, 1.9 * run, end);
    float aside = 1.0 - smoothstep(0.4 * STACK_SIDE, 1.7 * STACK_SIDE, side);
    if (down > 0.0) {
        float corner = mix(0.45, 1.0, smoothstep(0.12, 0.02, side));
        vec2 along = vec2(24.0 * at.x + 1.6 * sin(11.0 * at.x + seed), 3.6 * at.y + seed);
        result += 0.24 * down * corner * level * facets(along, 6.0 * dot_ + 0.03, 20u).xy;
    }
    if (aside > 0.0) {
        vec2 along = vec2(9.0 * at.x + seed, 13.0 * at.y + 0.7 * sin(9.0 * at.y + seed));
        result += 0.07 * aside * level * facets(along, 5.0 * dot_ + 0.05, 21u).xy;
    }
    // The pull creases it where it is about to tear.
    if (tear > 0.0) {
        vec2 creases = pull_folds(vec2(toward * at.x, at.y) - tear_front());
        result += vec2(toward * creases.x, creases.y);
    }
    // Without the cards nothing holds it flat.
    float empty = limp(at.y);
    if (empty > 0.0) {
        result += 0.55 * empty * slumped(at).xy;
        result += 0.13 * empty * facets(at * vec2(13.0, 10.0) + seed, 0.06, 43u).xy;
    }
    return result;
}

// Where it tears: nearly straight, as film does, with a few long, shallow steps.
float torn_edge(float x) {
    float step_ = 4.0 * x + 0.13 * seed;
    float along = fract(step_);
    float drop = random(vec2(floor(step_), 0.0), 50u) - 0.5;
    // It climbs slowly, and jumps back.
    float jag = drop * (along - smoothstep(0.93, 1.0, along));
    return TEAR_AT + 0.010 * jag + 0.007 * (noise(vec2(5.0 * x, seed), 51u) - 0.5);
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
    vec2 end = bend(run, 0.0).xy;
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

// Film in the light, `lamps` of which gets here. Where it is bare `silver`, it is a mirror.
// Elsewhere there is ink on it, which lets some of that through. It spreads reflections by `blur`,
// in radians.
vec3 film(vec3 printed, float silver, vec3 facing, float lamps, float blur) {
    vec3 place = v_place / window.y;
    vec3 to_eye = normalize(vec3(0.0, 0.0, EYE) - place);
    vec3 mirrored = reflect(-to_eye, facing);
    vec3 above = normalize(MAIN_LAMP - place);
    float shade = clamp(dot(facing, above) / above.z, 0.25, 1.25);
    float lift = mix(0.35, 1.0, lit);
    // Below the room is the mat, with a dull shine of the windows on it.
    float up = smoothstep(-0.12, 0.12, mirrored.z);
    float panes = windows(mirrored, blur);
    vec3 metal = mix(vec3(0.05, 0.07, 0.07) + 0.65 * panes, vec3(ceiling(mirrored) + panes), up);
    // It is a little hazy, so there is some light on it anywhere.
    metal += 0.07 * shade;
    // Through the ink, light gets lighter and dark gets darker. Seen straight on, print looks as
    // it does in its picture.
    const float USUAL = 0.27;
    vec3 through = 2.0 * metal / (metal + USUAL);
    vec3 colour = printed * mix(1.0, shade, 0.20);
    colour *= mix(mix(vec3(1.0), through, 0.42 * lift), 0.85 * metal, silver);
    colour *= 0.45 + 0.55 * lamps;
    vec3 spots = shine(place, mirrored, blur, 2.0 + 2.0 * silver);
    // Warm light makes silver look like brass, and dark ink look brown.
    spots = mix(spots, vec3(dot(spots, vec3(0.33))), 0.65);
    vec3 ink = 0.05 + 0.95 * pow(printed, vec3(0.75));
    vec3 light = spots * mix(0.035 + 0.45 * ink, vec3(0.45), silver);
    light += 0.045 * (1.0 - silver) * panes * up;
    light += shine(place, mirrored, 0.35, 2.0) * 0.14 * ink * (1.0 - silver);
    light *= lift * lamps;
    // Bright light never quite reaches white, so colours survive in it.
    return colour + max(1.0 - colour, 0.0) * (1.0 - exp(-light));
}

vec3 leaning(mat3 frame, vec2 lean) {
    return normalize(turn * (frame * vec3(lean, 1.0)));
}

const vec3 SILVER = vec3(0.93, 0.96, 1.0);

// Which of its smaller versions only has the overall light and dark of the picture left. That
// depends on how large it is, as there is a tiny one until the real one has arrived.
float coarse() {
    return log2(float(textureSize(picture, 0).y) / 87.5);
}

// How far the ridges of the crimp make the film lean to the side. They are only painted, so their
// light and dark has to tell.
float ridges(vec2 on_picture) {
    const vec3 EVEN = vec3(0.33);
    vec4 near = texture(picture, on_picture, 0.4);
    vec4 around = textureLod(picture, on_picture, coarse());
    if (piece == STRIP) {
        // On the inside, only what goes on all the way up is a ridge.
        near = vec4(0.0);
        for (float down = 0.02; down < 0.07; down += 0.015) {
            near += 0.25 * textureLod(picture, vec2(on_picture.x, down), coarse() - 2.4);
        }
        around = textureLod(picture, vec2(on_picture.x, 0.045), coarse());
    }
    float bright = dot(near.rgb / max(near.a, 0.02), EVEN);
    float usual = dot(around.rgb / max(around.a, 0.02), EVEN);
    float relief = (usual - bright) / (usual + 0.15);
    // Where they are narrower than a few dots of the screen, they would only flicker.
    const float RIDGE = 0.0086;
    float clear = smoothstep(2.0, 4.0, RIDGE / max(fwidth(v_at.x), 1e-6));
    // Faint ones are pressed almost as deep as the others.
    return clear * clamp(0.6 * relief / sqrt(abs(relief) + 0.005), -0.3, 0.3);
}

// How much of the film itself is to be seen here, with no ink on it. That is what is light and has
// no colour, close to the ends of the packs that have such film. Letters are too thin for it.
float silvery(vec2 at, vec2 on_picture, vec3 printed) {
    if (bare <= 0.0) return 0.0;
    vec4 around = textureLod(picture, on_picture, coarse());
    vec3 overall = to_light(around.rgb / max(around.a, 0.02));
    float pale = min(overall.r, min(overall.g, overall.b));
    float vivid = max(overall.r, max(overall.g, overall.b)) - pale;
    float white = min(printed.r, min(printed.g, printed.b));
    float light = smoothstep(0.30, 0.50, pale) * smoothstep(0.25, 0.50, white);
    float grey = 1.0 - smoothstep(0.10, 0.25, vivid);
    return 0.8 * light * grey * smoothstep(-0.004, 0.004, abs(at.y) - 0.5 + bare);
}

vec4 front_or_strip() {
    vec2 at = v_at;
    vec2 on_picture = vec2(at.x / WIDTH + 0.5, 0.5 - at.y);
    vec4 texel = texture(picture, on_picture, -0.6);
    vec3 printed = to_light(texel.rgb / max(texel.a, 0.004));
    float alpha = texel.a;
    float silver = silvery(at, on_picture, printed);
    float pressed = smoothstep(0.5 - FLAT_END - 0.004, 0.5 - FLAT_END + 0.004, abs(at.y));
    float ridge = ridges(on_picture) * pressed;
    float blur = mix(0.045, 0.13, pressed);

    float dot_ = dot_size / height;
    vec2 front = tear_front();
    float gone = dot(front - vec2(toward * at.x, at.y), PULL);
    bool torn = tear > 0.0 && (piece == STRIP || gone > 0.0);
    float past_edge = at.y - TEAR_AT;
    if (torn && abs(past_edge) < 0.03) past_edge = at.y - torn_edge(at.x);
    mat3 frame = mat3(1.0);
    float inside = 0.0;
    vec2 lean;
    vec3 to_eye = vec3(0.0, 0.0, EYE * window.y) - v_place;
    if (piece == STRIP) {
        alpha *= covered(-past_edge) * step(-0.002, gone);
        frame = bent_frame(v_bent.x, v_bent.y);
        // The same directions on a strip that comes off to the left.
        frame[0].yz *= toward;
        frame[1].x *= toward;
        frame[2].x *= toward;
        float seen = dot(turn * frame[2], normalize(to_eye));
        // It gets out of sight where it turns over.
        alpha *= clamp(0.6 * abs(seen) / max(fwidth(seen), 1e-6), 0.0, 1.0);
        inside = seen < 0.0 ? 1.0 : 0.0;
        lean = -(0.30 + 0.20 * smoothstep(0.0, 0.1, flown)) * crumple(at, 0.02).xy;
        lean -= 0.12 * facets(at * vec2(37.0, 26.0) + seed, 0.08, 61u).xy;
        lean *= smoothstep(0.0, 0.06, gone);
        // Close to the tear it was drawn out and is wavy.
        float close = exp(-max(past_edge, 0.0) / 0.010) * smoothstep(0.02, 0.06, gone);
        lean.x -= 0.35 * close * zigzag(38.0 * at.x + seed, 57u).y;
    } else {
        float kept = covered(past_edge);
        if (torn) alpha *= kept;
        const vec2 STEP = vec2(0.0012, 0.0);
        float here = swell(at);
        lean = -vec2(swell(at + STEP.xy) - here, swell(at + STEP.yx) - here) / STEP.x;
        // Turned far enough, its other side is behind the stack.
        float seen = dot(leaning(frame, lean), normalize(to_eye));
        alpha *= clamp(0.5 + seen / max(fwidth(seen), 1e-6), 0.0, 1.0);
        lean -= folds(at, dot_);
    }
    lean.x += (inside > 0.5 ? 0.9 : 0.7) * ridge;
    if (inside > 0.5) {
        printed = SILVER;
        silver = 1.0;
        blur = 0.05;
    }
    // Before it gave way, the film was drawn out along the tear. The print is gone there, and it
    // curls up in a thin lip.
    if (torn && abs(past_edge) < 0.02) {
        float away = abs(past_edge);
        float wave = noise(vec2(17.0 * at.x, 7.0), 53u);
        float wide = 0.0014 + 0.0032 * wave * wave;
        float lip = clamp((wide - away) / dot_ + 0.5, 0.0, 1.0);
        // Small folds next to it, all pointing at the edge.
        float drawn = exp(-away / 0.005) * smoothstep(0.35, 0.8, noise(vec2(9.0 * at.x, 3.0), 54u));
        lean.x += 0.5 * drawn * zigzag(170.0 * at.x, 55u).y;
        // Where it is too thin for anyone to see that it is round, all of it leans the same way.
        float round_ = (1.0 - away / wide) * smoothstep(3.0, 6.0, wide / dot_);
        vec2 rolled = vec2(noise(vec2(23.0 * at.x, 2.0), 56u) - 0.5, 0.45 + 0.9 * (wave - 0.5));
        rolled.y += 1.2 * (round_ - 0.5 * smoothstep(3.0, 6.0, wide / dot_));
        lean = mix(lean, rolled, lip);
        printed = mix(printed, SILVER, lip);
        silver = mix(silver, 1.0, lip);
        blur = mix(blur, 0.10, lip);
    }
    vec3 normal = leaning(frame, lean) * (inside > 0.5 ? -1.0 : 1.0);
    // What turns a lot within a dot of the screen shows all it mirrors there at once.
    blur = min(length(vec2(blur, 0.7 * length(fwidth(normal)))), 0.6);
    float lamps = piece == FRONT ? 1.0 - 0.8 * strip_shadow(v_place) : 1.0;
    vec4 painted = vec4(to_stored(film(printed, silver, normal, lamps, blur)), 1.0) * alpha;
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
    vec2 lean = -0.28 * facets(vec2(11.0 * at.x + 2.0 * at.y, 7.0 * at.y) + seed, 0.04, 62u).xy;
    lean -= 0.12 * facets(vec2(31.0 * at.x, 17.0 * at.y) + seed, 0.06, 63u).xy;
    // The lip along its edge.
    float wide = 0.0012 + 0.0016 * noise(vec2(13.0 * at.x, 9.0), 53u);
    float lip = clamp((wide - edge + at.y) * height / dot_size + 0.5, 0.0, 1.0);
    lean = mix(lean, vec2(noise(vec2(19.0 * at.x, 4.0), 56u) - 0.5, 0.5), lip);
    vec3 normal = leaning(mat3(1.0), lean);
    float blur = min(length(vec2(0.05, 0.7 * length(fwidth(normal)))), 0.6);
    // Little light gets in there.
    float depth = smoothstep(-0.030, 0.026, at.y - TEAR_AT);
    vec3 colour = film(SILVER, 1.0, normal, depth, blur) * mix(0.15, 1.0, depth);
    return vec4(to_stored(colour), 1.0) * alpha;
}

void main() {
    vec4 painted;
    if (piece == SHADOW) painted = vec4(0.0, 0.0, 0.0, shadow(v_place));
    else if (piece == INSIDE) painted = mouth();
    else painted = front_or_strip();
    result = painted * opacity;
}
