// Cosmic foil: a gem of crumpled rainbow foil in space. Fine rings are engraved in the dark
// around it, like those of a fingerprint, and frame and lettering are stamped in gold.

const vec2 GEM = vec2(-0.001, 0.059);
const vec2 GEM_SIZE = vec2(0.1715, 0.244);

// How much of this spot is gold: all that is yellow in the two bars, which every card of this
// kind has in the same place.
float stamped(vec2 at) {
    vec3 colour = to_stored(ink(at));
    float yellow = (2.0 * colour.g - colour.r - colour.b) / (colour.r + 0.12);
    float bars = step(0.375, at.y) + step(abs(at.y + 0.354), 0.043);
    yellow = smoothstep(0.03, 0.10, yellow + 0.08 * smoothstep(0.75, 0.9, colour.r));
    return bars * yellow * smoothstep(0.18, 0.30, colour.r);
}

vec4 coating(Spot spot, vec3 printed) {
    const float RINGS = 165.0;
    vec2 from_gem = spot.at - GEM;
    float pixel = dot_size / height;
    float in_gem = (length(from_gem / GEM_SIZE) - 1.0) * GEM_SIZE.x;
    in_gem = 1.0 - smoothstep(-pixel, pixel, in_gem);
    vec2 bend = vec2(0.08, 0.05) * spot.at;

    // The foil of the gem looks as if it was crumpled and smoothed out again.
    vec2 crumple = vec2(0.0);
    vec2 bumps = vec2(20.0, 32.0) * turned(spot.at, 0.7);
    for (int i = 0; i < 2; i++) {
        float side = noise(bumps, 3u) < 0.5 ? -1.0 : 1.0;
        crumple += 0.19 * visible(280.0) * side * noise_slope(bumps, 3u);
        bumps = 2.2 * turned(bumps, 0.5) + 2.0 * crumple;
    }

    // The rings come and go along their way. Where they are finer than the screen, they are
    // left out.
    vec2 stretched = vec2(1.0, 0.8) * from_gem;
    float away = max(length(stretched), 1e-4);
    float patches = noise(vec2(25.0 * away, 9.0) + 1.8 * stretched / away, 6u);
    float ring = cos(6.2832 * (RINGS * away + 1.2 * noise(16.0 * spot.at, 7u)));
    ring *= 0.13 * patches * max(2.0 * visible(4.0 * RINGS) - 1.0, 0.0);
    vec2 engraved = ring * vec2(1.0, 0.8) * stretched / away;

    // What is stamped gets pressed into the card, so its edges lean.
    float gold = stamped(spot.at);
    const vec2 STEP = vec2(0.0018, 0.0);
    vec2 slope = vec2(
        stamped(spot.at + STEP.xy) - stamped(spot.at - STEP.xy),
        stamped(spot.at + STEP.yx) - stamped(spot.at - STEP.yx)
    );
    vec2 lean = bend + mix(mix(engraved, crumple, in_gem), 0.07 * slope, gold);
    vec3 glint = shine(spot, lean, mix(0.18, 0.09, in_gem));

    // Nebulae and gem are foil under the ink, both rather pale. That of the gem leans to one
    // side, so that its creases flash in colours and not just in white.
    vec3 film = iris(spot, bend + in_gem * vec2(0.18, 0.13), mix(0.95, 0.80, in_gem), 0.7);
    film = mix(vec3(dot(film, vec3(0.33))), film, mix(0.35, 0.6, in_gem));
    float bright = max(printed.r, 1.5 * printed.g);
    vec3 nebula = 1.6 * film * printed * smoothstep(0.03, 0.12, bright);
    vec3 gem = 0.3 * film * printed + glint * (0.3 + 2.8 * film) * (0.45 + 0.35 * printed);

    // Only the dark is engraved, but neither the inside of the bars nor the black strip below.
    vec2 bar = abs(spot.at - vec2(0.0, spot.at.y > 0.0 ? 0.424 : -0.354)) - vec2(0.33, 0.035);
    float space = (1.0 - smoothstep(0.03, 0.12, bright)) * step(0.0, max(bar.x, bar.y));
    nebula += 0.24 * space * step(-0.43, spot.at.y) * glint;

    vec3 light = mix(nebula, gem, in_gem) + varnish(spot, bend);
    vec3 mirror = 3.4 * glint * vec3(1.0, 0.70, 0.24);
    return mix(vec4(light, mix(0.85, 0.66, in_gem)), vec4(mirror, 0.20), gold);
}
