// A card: a thin slab with round corners, a picture on it and its shadow on the mat.
//
// Lengths on the card are measured in its height.

uniform sampler2D picture;
in vec2 v_mat; // the point of the mat behind this pixel
out vec4 result;

const vec2 HALF_SIZE = vec2(0.5 * ASPECT, 0.5);
const float THICKNESS = 0.0045;
const vec3 PAPER = vec3(0.72, 0.70, 0.66);

float outside_card(vec2 at) {
    return outside(at, HALF_SIZE, corner);
}

// How much of a pixel lies inside, given how far its middle is outside.
float covered(float distance) {
    return clamp(0.5 - distance / max(fwidth(distance), 1e-6), 0.0, 1.0);
}

// Everything about the point of the card that is being looked at.
struct Spot {
    vec2 at;     // from the middle of the card, x to the right as seen, y up
    vec3 place;  // in heights of the window
    vec3 to_eye;
    vec3 right;
    vec3 up;
    vec3 facing;
};

// Grooves too fine to see. They smear light along their length and split it into colours
// across it, which is what makes a foil.
struct Film {
    vec2 lean;     // how the surface tips here, against the rest of the card
    float across;  // the direction across the grooves, in radians
    float spacing; // of the grooves, in micrometres
    float smear;   // how far light spreads along them, in radians
    float focus;   // how little it spreads the other way
    float white;   // how much of it is not split at all
};

vec3 leaning(Spot spot, vec2 lean) {
    // Light is never quite still, or a card that nobody touches would look dead.
    lean += (1.0 - lit) * 0.035 * vec2(sin(0.6 * time + seed), cos(0.43 * time + 2.0 * seed));
    return normalize(spot.facing + lean.x * spot.right + lean.y * spot.up);
}

// The lamps as they show on a surface that spreads reflections by `blur`, in radians.
vec3 shine(Spot spot, vec2 lean, float blur) {
    vec3 mirrored = reflect(-spot.to_eye, leaning(spot, lean));
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        Lamp lamp = lamp(i, hand);
        vec3 way = lamp.at - spot.place;
        float distance = length(way);
        float wide = length(vec2(lamp.size / distance, blur));
        float off = length(mirrored - way / distance) / wide;
        // A larger spot of light is a dimmer one.
        float dimmer = lamp.size / distance / wide;
        total += lamp.colour * exp(-off * off * off) * mix(dimmer, 1.0, 0.35);
    }
    return total;
}

// The lamps in such a film.
vec3 rainbow(Spot spot, Film film) {
    vec3 facing = leaning(spot, film.lean);
    vec3 split = cos(film.across) * spot.right + sin(film.across) * spot.up;
    split = normalize(split - facing * dot(split, facing));
    vec3 along = cross(facing, split);
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        Lamp lamp = lamp(i, hand);
        vec3 way = lamp.at - spot.place;
        float distance = length(way);
        float size = 0.3 * lamp.size / distance;
        vec3 both = way / distance + spot.to_eye;
        float smeared = dot(both, along) / length(vec2(size, film.smear));
        float off = abs(dot(both, split));
        float straight = off / length(vec2(size, film.focus));
        vec3 colours = film.white * vec3(exp(-straight * straight));
        // Every whole number of wavelengths gives another rainbow, each wider and fainter.
        for (int order = 1; order <= 4; order++) {
            colours += spectrum(off * film.spacing / float(order)) / float(order);
        }
        total += lamp.colour * colours * exp(-smeared * smeared);
    }
    return total;
}

// What the lamps add to the ink at this spot, and in the last part how much of its own
// brightness the ink keeps. Each finish brings its own, see the folder "films".
vec4 coating(Spot spot, vec3 printed);

// How well details can be seen of which there are so many in the height of a card: 1 if they
// are larger than the dots of the screen, less and less if they are smaller.
float visible(float count) {
    return clamp(height / (count * dot_size), 0.0, 1.0);
}

// Fine grain from -0.5 to 0.5.
vec2 grain(vec2 at, float count) {
    return (random2(at * count, 1u) - 0.5) * visible(count);
}

// How much of a film shows through the ink on top of it. Even black lets a little pass, but
// under text boxes and light frames there is white paint that hides most of it.
vec3 through(vec3 printed) {
    float white = smoothstep(0.45, 0.85, min(printed.r, min(printed.g, printed.b)));
    return (0.07 + 0.93 * pow(printed, vec3(0.8))) * (1.0 - 0.55 * white);
}

// The picture without its transparent corners, as light.
vec3 ink(vec2 at) {
    // Stay a little inside, where the picture is solid.
    const float SEAM = 0.0022;
    vec2 inner = HALF_SIZE - corner;
    vec2 past = max(abs(at) - inner, 0.0);
    float over = length(past) - (corner - SEAM);
    if (over > 0.0) at -= sign(at) * past * over / length(past);
    vec4 texel = texture(picture, vec2(at.x / ASPECT + 0.5, 0.5 - at.y), -0.6);
    return to_light(texel.rgb / max(texel.a, 0.02));
}

// The line with the artist and the copyright stays easy to read.
float credits(vec2 at) {
    return smoothstep(-0.452, -0.428, at.y);
}

vec3 face(Spot spot) {
    vec3 printed = ink(spot.at);
    // At rest a card has just the colours of its picture.
    vec3 above = normalize(MAIN_LAMP - spot.place);
    float shade = dot(spot.facing, above) / above.z;
    vec4 coat = coating(spot, printed);
    vec3 colour = printed * mix(1.0, clamp(shade, 0.35, 1.12), 0.55 * lit);
    colour *= mix(1.0, coat.a, lit);
    // Untouched, a foil only glimmers.
    vec3 light = coat.rgb * mix(0.30, 1.0, lit) * mix(0.4, 1.0, credits(spot.at));
    // Bright light never quite reaches white, so colours survive in it.
    return colour + (1.0 - colour) * (1.0 - exp(-light));
}

vec3 rim(Spot spot, vec2 at) {
    vec2 past = abs(at) - HALF_SIZE + corner;
    vec2 out_ = past.x > 0.0 && past.y > 0.0 ? normalize(past) : step(past.yx, past.xy);
    out_ *= sign(at);
    vec3 facing = normalize(out_.x * turn[0] + out_.y * turn[1]);
    float light = max(dot(facing, normalize(MAIN_LAMP - spot.place)), 0.0);
    return PAPER * (0.30 + 0.75 * light);
}

// How dark the mat is under the card.
float shadow(vec3 at) {
    vec3 facing = turn[2];
    float result = 0.0;
    // From the lamp, and from the light that comes from everywhere above.
    for (int i = 0; i < 2; i++) {
        vec3 way = i == 0 ? MAIN_LAMP * window.y - at : vec3(0.0, 0.0, 4.0 * window.y);
        float size = i == 0 ? MAIN_LAMP_SIZE * window.y * 0.45 : 1.6 * window.y;
        float slant = dot(facing, way);
        slant = abs(slant) < 1e-3 ? 1e-3 : slant;
        float t = dot(facing, center - at) / slant;
        if (t <= 0.0 || t >= 0.9) continue;
        vec2 hit = ((at + way * t - center) * turn).xy / height;
        float soft = (size * t / (1.0 - t) + 1.2) / height;
        soft /= max(abs(slant) / length(way), 0.3);
        float inside = 1.0 - smoothstep(-soft, soft, outside_card(hit));
        result = 1.0 - (1.0 - result) * (1.0 - inside * (i == 0 ? 0.50 : 0.38));
    }
    return result;
}

// Light on the mat that comes out from under the card.
vec3 light_below(vec3 at) {
    float rise = dot(turn[2], center - at) / (abs(turn[2].z) < 0.05 ? 0.05 : turn[2].z);
    vec2 hit = ((at + vec3(0.0, 0.0, rise) - center) * turn).xy / height;
    float away = max(outside_card(hit), 0.0) / glow.w;
    vec2 way = (at - center).xy;
    float angle = atan(way.y, way.x);
    float beam = sin(angle * 7.0 + 0.5 * time) * sin(angle * 11.0 - 0.31 * time + 1.0)
        + sin(angle * 5.0 - 0.43 * time);
    float reach = mix(1.0, 0.55 + 0.75 * smoothstep(-0.6, 1.4, beam), beams);
    return glow.rgb * exp(-3.2 * away / reach) * smoothstep(1.6, 0.9, away);
}

void main() {
    vec3 eye = vec3(0.0, 0.0, EYE * window.y);
    vec3 way = vec3(v_mat, 0.0) - eye;
    // The same ray in the card's own directions.
    vec3 from = (eye - center) * turn / height;
    vec3 ray = way * turn / height;
    float side = from.z < 0.0 ? -1.0 : 1.0;
    ray.z = -side * max(-side * ray.z, 1e-4);
    float t = (0.5 * THICKNESS - side * from.z) / (side * ray.z);
    float t_far = (-0.5 * THICKNESS - side * from.z) / (side * ray.z);
    vec2 at = from.xy + ray.xy * t;
    vec2 at_far = from.xy + ray.xy * t_far;

    // Where the ray gets closest to the middle of the card between its two faces.
    float low = 0.0;
    float high = 1.0;
    for (int i = 0; i < 9; i++) {
        float third = (high - low) / 3.0;
        bool lower = outside_card(mix(at, at_far, low + third))
            < outside_card(mix(at, at_far, high - third));
        if (lower) high -= third;
        else low += third;
    }
    vec2 closest = mix(at, at_far, low);
    float distance = outside_card(at);
    float on_card = covered(min(distance, outside_card(closest)));
    float on_face = covered(distance);

    vec4 painted = vec4(0.0);
    if (on_card > 0.0) {
        Spot spot;
        spot.at = vec2(side * at.x, at.y);
        spot.place = (eye + way * t) / window.y;
        spot.to_eye = normalize(eye / window.y - spot.place);
        spot.right = side * turn[0];
        spot.up = turn[1];
        spot.facing = side * turn[2];
        vec3 light = mix(rim(spot, closest), face(spot), on_face);
        painted = vec4(to_stored(light), 1.0) * on_card;
    }
    vec3 mat_ = vec3(v_mat, 0.0);
    vec4 below = vec4(0.0, 0.0, 0.0, shadow(mat_));
    if (glow.w > 0.0) {
        // Where light comes out, there is no shadow.
        vec3 light = light_below(mat_);
        below = vec4(to_stored(light), below.a * exp(-4.0 * max(light.r, max(light.g, light.b))));
    }
    result = (painted + below * (1.0 - painted.a)) * opacity;
}
