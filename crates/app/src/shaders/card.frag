// A card: a thin slab with round corners, a picture on it and its shadow on the mat. Or a pile
// of cards, which is a thicker one.
//
// Lengths on the card are measured in its height.

uniform sampler2D picture;
in vec2 v_mat; // the point of the mat behind this pixel
out vec4 result;

const vec2 HALF_SIZE = vec2(0.5 * ASPECT, 0.5);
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
        if (is_off(i, hand)) break;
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

// The clear coat on top of the ink, on plain cards and foils alike. A lamp shows in it as one
// wide, soft haze, the same over the border, the picture and the text. Dull cards only get a
// little brighter all over.
vec3 varnish(Spot spot, vec2 lean) {
    return mix(0.04, 0.15, gloss) * shine(spot, lean, mix(0.55, 0.17, gloss))
        + 0.07 * gloss * shine(spot, lean, 0.36);
}

// The lamps in such a film.
vec3 rainbow(Spot spot, Film film) {
    vec3 facing = leaning(spot, film.lean);
    vec3 split = cos(film.across) * spot.right + sin(film.across) * spot.up;
    split = normalize(split - facing * dot(split, facing));
    vec3 along = cross(facing, split);
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        if (is_off(i, hand)) break;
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

// The lamps in a film whose grooves run in all directions. Each lamp is a white spot in the
// middle of one wide rainbow.
vec3 iris(Spot spot, vec2 lean, float spacing, float white) {
    vec3 facing = leaning(spot, lean);
    vec3 total = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        if (is_off(i, hand)) break;
        Lamp lamp = lamp(i, hand);
        vec3 both = normalize(lamp.at - spot.place) + spot.to_eye;
        float off = length(both - facing * dot(both, facing));
        // The brightest lamp leads, or their colours would add up to white.
        total += lamp.colour * lamp.colour
            * (spectrum(off * spacing) + white * exp(-off * off * 30.0));
    }
    return total;
}

// Traditional foil: a perfectly smooth film. Each lamp shows as one wide rainbow in it, all the
// way across the card. This is what commons have, so the print still leads. Some other foils are
// this with something on top.
vec4 traditional(Spot spot, vec2 lean, vec3 printed) {
    vec3 film = 1.45 * iris(spot, lean, 0.9, 0.7);
    film = mix(vec3(dot(film, vec3(0.33))), film, 0.92);
    // Light ink lets all of it through, black next to nothing.
    vec3 light = film * (0.006 + 0.994 * pow(printed, vec3(0.78)));
    light += 0.7 * varnish(spot, lean);
    // Nobody would tell a foil from other cards if it were just as still on the table.
    light *= mix(3.0, 1.0, lit);
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    return vec4(light, 1.0 - 0.42 * smoothstep(0.05, 0.8, bright));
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

// How far the picture moves from one dot of the screen to the next. Graphics cards can only
// tell that by themselves where all dots go through the same steps.
vec2 step_right;
vec2 step_up;

// The picture without its transparent corners, as light.
vec3 ink(vec2 at) {
    // Stay a little inside, where the picture is solid.
    const float SEAM = 0.0022;
    vec2 inner = HALF_SIZE - corner;
    vec2 past = max(abs(at) - inner, 0.0);
    float over = length(past) - (corner - SEAM);
    if (over > 0.0) at -= sign(at) * past * over / length(past);
    vec4 texel = textureGrad(
        picture, vec2(at.x / ASPECT + 0.5, 0.5 - at.y), step_right, step_up
    );
    return to_light(texel.rgb / max(texel.a, 0.02));
}

// The line with the artist and the copyright stays easy to read, as reflections are faint there.
float credits(vec2 at) {
    return mix(0.4, 1.0, smoothstep(artist, artist + 0.024, at.y));
}

float outside_plate(vec2 at) {
    return outside(at - plate.xy, plate.zw, 0.42 * plate.w);
}

// The light parts of the stamp are foil. Between strokes the field is dark ink.
float metal_share(vec3 printed) {
    return smoothstep(0.09, 0.56, max(printed.r, max(printed.g, printed.b)));
}

float on_metal(vec2 at) {
    return metal_share(ink(at)) * step(outside_plate(at), 0.0);
}

// The metal is pressed onto an opaque field. The narrow bevel catches a highlight
// on the side facing the lamp, while the flat tops reflect the room more softly.
vec4 number_plate(Spot spot, vec3 printed, vec4 below) {
    float inside = clamp(0.5 - outside_plate(spot.at) * height / dot_size, 0.0, 1.0);
    if (inside == 0.0) return below;

    vec2 edge = vec2(0.045 * plate.w, 0.0);
    vec2 slope = vec2(
        on_metal(spot.at - edge.xy) - on_metal(spot.at + edge.xy),
        on_metal(spot.at - edge.yx) - on_metal(spot.at + edge.yx)
    );
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 gleam = shine(spot, lean + 0.20 * slope, 0.10);
    vec3 soft = shine(spot, lean, 0.42);
    vec3 lamp = MAIN_LAMP - spot.place;
    vec2 from = normalize(vec2(dot(lamp, spot.right), dot(lamp, spot.up)) + 1e-4);
    float bevel = clamp(dot(slope, from), -1.0, 1.0);
    // A broad unsplit streak travels across the pressed foil as the card turns.
    vec3 mirror = reflect(-spot.to_eye, leaning(spot, lean + 0.10 * slope));
    vec3 off = (mirror * length(lamp) - lamp) / MAIN_LAMP_SIZE;
    float across = dot(off, spot.right);
    float streak = exp(-2.5 * across * across - 0.08 * dot(off, off));
    float kept = mix(0.72, 0.60, lit) + 0.19 * bevel;
    vec3 reflection = printed * (1.8 * gleam + 0.65 * soft + streak);
    vec4 metal = vec4(reflection * mix(0.50, 1.0, lit), kept);
    vec4 ground = vec4(0.018 * soft, 1.0);
    return mix(below, mix(ground, metal, metal_share(printed)), inside);
}

vec3 face(Spot spot) {
    vec3 printed = ink(spot.at);
    // At rest a card has just the colours of its picture.
    vec3 above = normalize(MAIN_LAMP - spot.place);
    float shade = dot(spot.facing, above) / above.z;
    vec4 coat = coating(spot, printed);
    // Untouched, a foil only glimmers.
    coat = vec4(coat.rgb * mix(0.25, 0.85, lit), mix(1.0, coat.a, lit));
    if (plate.z > 0.0) coat = number_plate(spot, printed, coat);
    vec3 colour = printed * mix(1.0, clamp(shade, 0.35, 1.12), 0.55 * lit) * coat.a;
    vec3 light = coat.rgb * credits(spot.at);
    // Bright light never quite reaches white, so colours survive in it.
    return colour + (1.0 - colour) * (1.0 - exp(-light));
}

vec3 rim(Spot spot, vec2 at) {
    vec2 past = abs(at) - HALF_SIZE + corner;
    vec2 out_ = past.x > 0.0 && past.y > 0.0 ? normalize(past) : step(past.yx, past.xy);
    out_ *= sign(at);
    vec3 facing = normalize(out_.x * turn[0] + out_.y * turn[1]);
    float light = max(dot(facing, normalize(MAIN_LAMP - spot.place)), 0.0);
    return PAPER * (0.30 + 0.75 * light) + 0.6 * glow.rgb;
}

// What sticks out from under the first card of a pile. The point where the others are looked
// at moves by `down` from one to the next, and by `pixel` to the next dot of the screen.
vec4 beneath(vec2 at, vec2 down, float pixel, vec3 paper) {
    vec4 result = vec4(0.0);
    int count = int(thick / CARD + 0.5);
    for (int i = 1; i < count; i++) {
        // They never lie exactly on top of each other. Counted from the lowest one, so that
        // the rest stays as it is when one is taken off.
        vec2 off = random2(vec2(float(count - i), 0.0), 71u) - 0.5;
        off = 0.005 * off + float(i) * vec2(0.0011, -0.0009);
        vec2 here = at + float(i) * down - off;
        float on_face = clamp(0.5 - outside_card(here) / pixel, 0.0, 1.0);
        float on_card = clamp(0.5 - outside_card(here + down) / pixel, on_face, 1.0);
        vec3 colour = mix(paper, vec3(border), on_face / max(on_card, 1e-3));
        result += vec4(colour, 1.0) * on_card * (1.0 - result.a);
    }
    return result;
}

// How much of a round light the card covers. It appears around `at` on the card, and reaches
// as far to the sides and up and down as `spot`.
float blocked(vec2 at, vec2 spot) {
    vec2 part = smoothstep(-spot, spot, at + HALF_SIZE) - smoothstep(-spot, spot, at - HALF_SIZE);
    return part.x * part.y;
}

// How dark the mat is under the card.
float shadow(vec3 at) {
    float result = 0.0;
    // From the lamp, and from the light that comes from everywhere above.
    for (int i = 0; i < 2; i++) {
        vec3 way = i == 0 ? MAIN_LAMP * window.y - at : vec3(0.0, 0.0, 4.0 * window.y);
        float size = i == 0 ? MAIN_LAMP_SIZE * window.y * 0.7 : 1.6 * window.y;
        vec3 slant = way * turn;
        if (abs(slant.z) < 1e-3 * window.y) slant.z = 1e-3 * window.y;
        float t = dot(turn[2], center - at) / slant.z;
        if (t <= 0.0 || t >= 1.0) continue;
        vec2 hit = ((at + way * t - center) * turn).xy / height;
        float soft = (size * t + 1.2) / height;
        // Light from the side is drawn out on the card, so that little of it gets covered.
        vec2 drawn_out = slant.xy / slant.z;
        vec2 spot = soft * sqrt(1.0 + drawn_out * drawn_out);
        // Seen along its edge, a card would throw a shadow from next to the lamp.
        float inside = blocked(hit, spot) * (1.0 - smoothstep(0.4, 0.9, t));
        // The round corners only show in a sharp shadow.
        float rounded = 1.0 - smoothstep(-soft, soft, outside_card(hit));
        float blurred = smoothstep(0.5 * corner, 2.0 * corner, max(spot.x, spot.y));
        inside = min(inside, mix(rounded, 1.0, blurred));
        result = 1.0 - (1.0 - result) * (1.0 - inside * (i == 0 ? 0.50 : 0.38));
    }
    return result;
}

// Where a point of the card is seen, `at` being a corner of it from -1 to 1.
vec2 seen(vec2 at) {
    vec2 inner = at * (HALF_SIZE - corner) * height;
    vec3 place = center + inner.x * turn[0] + inner.y * turn[1];
    return place.xy * EYE * window.y / (EYE * window.y - place.z);
}

// How far the edge of the card is from here on the screen, in heights of the card.
float from_outline(vec2 at) {
    vec2 ends[4] = vec2[4](
        seen(vec2(-1.0, -1.0)), seen(vec2(1.0, -1.0)), seen(vec2(1.0, 1.0)), seen(vec2(-1.0, 1.0))
    );
    float nearest = 1e6;
    vec2 sides = vec2(0.0);
    for (int i = 0; i < 4; i++) {
        vec2 edge = ends[(i + 1) % 4] - ends[i];
        vec2 way = at - ends[i];
        vec2 off = way - edge * clamp(dot(way, edge) / max(dot(edge, edge), 1e-4), 0.0, 1.0);
        nearest = min(nearest, length(off));
        float side = edge.x * way.y - edge.y * way.x;
        sides += vec2(side > 0.0, side < 0.0);
    }
    bool inside = max(sides.x, sides.y) > 3.5;
    return inside ? 0.0 : max(nearest / height - corner, 0.0);
}

// Light that comes out from under the card, with rays if it is something special.
vec3 light_below(vec2 at) {
    float away = from_outline(at) / glow.w;
    // Two rings of noise that turn against each other.
    vec2 way = normalize(at - seen(vec2(0.0)) + 0.01);
    vec2 slow = vec2(cos(0.11 * time), sin(0.11 * time));
    vec2 back = vec2(cos(0.17 * time), -sin(0.17 * time));
    float rays = noise(3.3 * mat2(slow.x, slow.y, -slow.y, slow.x) * way + 40.0, 31u)
        * noise(8.0 * mat2(back.x, back.y, -back.y, back.x) * way + 80.0, 32u);
    rays = beams * smoothstep(0.14, 0.62, rays) * exp(-1.3 * away);
    float edge = exp(-16.0 * away);
    vec3 hot = mix(glow.rgb, vec3(max(glow.r, max(glow.g, glow.b))), 0.45 * edge);
    float ends = 1.0 - smoothstep(0.5, 1.6, away);
    return hot * (1.6 * edge + 0.40 * exp(-3.2 * away) + 0.8 * rays) * ends;
}

void main() {
    vec3 eye = vec3(0.0, 0.0, EYE * window.y);
    vec3 way = vec3(v_mat, 0.0) - eye;
    // The same ray in the card's own directions.
    vec3 from = (eye - center) * turn / height;
    vec3 ray = way * turn / height;
    float side = from.z < 0.0 ? -1.0 : 1.0;
    ray.z = -side * max(-side * ray.z, 1e-4);
    float t = (0.5 * thick - side * from.z) / (side * ray.z);
    float t_far = (0.5 * thick - CARD - side * from.z) / (side * ray.z);
    vec2 at = from.xy + ray.xy * t;
    vec2 at_far = from.xy + ray.xy * t_far;

    // A bit less than it really is keeps the picture crisp.
    step_right = 0.66 * dFdx(at) / vec2(ASPECT, 1.0);
    step_up = 0.66 * dFdy(at) / vec2(ASPECT, 1.0);
    float pixel = 0.5 * (length(dFdx(at)) + length(dFdy(at)));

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
    // Rays that only meet the plane of the card below the mat miss the card itself.
    if (t > 1.02) on_card = 0.0;
    float on_face = covered(distance);

    vec4 painted = vec4(0.0);
    bool on_pile = thick > 1.5 * CARD && distance < 0.05;
    if (on_card > 0.0 || on_pile) {
        Spot spot;
        spot.at = vec2(side * at.x, at.y);
        spot.place = (eye + way * t) / window.y;
        spot.to_eye = normalize(eye / window.y - spot.place);
        spot.right = side * turn[0];
        spot.up = turn[1];
        spot.facing = side * turn[2];
        vec3 paper = rim(spot, closest);
        vec3 light = on_card > 0.0 ? mix(paper, face(spot), on_face) : paper;
        painted = vec4(to_stored(light), 1.0) * on_card;
        if (on_pile) {
            vec4 others = beneath(at, at_far - at, pixel, paper);
            others.rgb = to_stored(others.rgb / max(others.a, 1e-3)) * others.a;
            painted += others * (1.0 - painted.a);
        }
    }
    vec3 mat_ = vec3(v_mat, 0.0);
    vec4 below = vec4(0.0, 0.0, 0.0, dark * shadow(mat_));
    if (glow.w > 0.0) {
        // It adds to the light of the mat, which is about this bright, until it outshines it.
        // There is no shadow where it comes out.
        const float MAT = 0.24;
        vec3 light = light_below(v_mat);
        float most = max(light.r, max(light.g, light.b));
        float left = exp(-2.5 * most);
        below.rgb = to_stored(to_light(vec3(MAT)) + light) - MAT * left;
        below.a = 1.0 - left * (1.0 - below.a * exp(-5.0 * most));
    }
    result = (painted + below * (1.0 - painted.a)) * opacity;
}
