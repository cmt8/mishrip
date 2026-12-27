// Facet foil: like a cracked mirror, large planes that each hold one soft highlight.

const vec2 SHARDS = vec2(5.5, 10.0); // how many there are in the height of a card, both ways

// The lamps in the planes. A plane is bent a little, mostly one way, so that a lamp shows in it
// as a short streak, cut off where the plane ends.
vec3 planes(Spot spot) {
    uint salt = 32u * uint(seed);
    // Two layers of long shards on top of each other cut each other into planes.
    Shard first = shard(turned(spot.at, 0.7) * SHARDS, salt);
    Shard second = shard(turned(spot.at, 2.2) * SHARDS, salt + 1u);
    vec2 plane = first.cell + 64.0 * second.cell;
    float edge = min(first.edge, second.edge) / 7.5;

    vec2 middle = turned((first.cell + random2(first.cell, salt)) / SHARDS, -0.7);
    vec2 way = spot.at - middle;
    float angle = 6.2832 * random(plane, salt + 2u);
    vec2 across = vec2(cos(angle), sin(angle));
    vec2 lean = 1.5 * (random2(plane, salt + 3u) - 0.5);
    lean += mix(2.5, 11.0, random(plane, salt + 4u)) * dot(way, across) * across + 0.8 * way;
    // Where the light fades, it breaks up into fine grain.
    lean += 0.05 * grain(spot.at, 900.0);
    vec3 light = 11.0 * shine(spot, lean, 0.03) + shine(spot, lean, 0.25);
    return light * clamp(edge * height / dot_size, 0.0, 1.0);
}

vec4 coating(Spot spot, vec3 printed) {
    float dullest = min(printed.r, min(printed.g, printed.b));
    float brightest = max(printed.r, max(printed.g, printed.b)) + 0.01;
    // The white of letters stays plain, and so does the strip below, except for shards on it.
    float strip = 1.0 - smoothstep(-0.43, -0.42, spot.at.y);
    float plain = max(smoothstep(0.45, 0.80, dullest),
        strip * (1.0 - smoothstep(0.10, 0.25, brightest - dullest)));
    // Black ink leaves just a dim patch of a highlight.
    float dimmed = mix(0.2, 1.0, smoothstep(0.0, 0.2, brightest));
    vec3 light = planes(spot) * through(printed) * dimmed * (1.0 - plain);

    // The rims of the drawn shards are bare foil. They are printed in pure colours, which run
    // with their direction and so tell which way they lean. Red and cyan are in the art as well.
    float rim = smoothstep(0.55, 0.85, max(printed.g, printed.b))
        * (1.0 - smoothstep(0.04, 0.12, dullest / brightest))
        * (1.0 - smoothstep(0.20, 0.45, min(printed.g, printed.b) - printed.r));
    Film film;
    film.lean = 0.4 * (vec2(printed.r - printed.b, printed.g) / brightest - vec2(0.0, 0.5));
    film.across = 0.8;
    film.spacing = 1.3;
    film.smear = 0.5;
    film.focus = 0.15;
    film.white = 1.0;
    light += 3.5 * rim * rainbow(spot, film);

    // Without a lamp in it, bright art looks much deeper than on plain card.
    float kept = mix(0.75, 0.42, smoothstep(0.05, 0.60, brightest));
    return vec4(light, mix(kept, 1.0, plain));
}
