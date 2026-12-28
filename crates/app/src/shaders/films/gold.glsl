// The golden chocobo: raised gold, smooth as a mirror, on a film whose rainbow lies in broad
// horizontal bands. The yellow ink on the film is satin, and where the picture is white there
// is no ink at all.

// How much of this point is raised gold. In the picture that is one flat colour, only a little
// redder than the sky. In the dark bars, where thin letters blur, everything yellow is gold.
float raised(vec2 at) {
    // The two lines at the bottom are only printed.
    if (at.y < -0.432) return 0.0;
    const vec3 GOLD = vec3(0.976, 0.763, 0.148);
    vec3 stored = to_stored(ink(at));
    bool name = abs(at.y - 0.422) < 0.032 && abs(at.x) < 0.318;
    bool type = abs(at.y + 0.372) < 0.060 && abs(at.x) < 0.318;
    bool number = abs(at.y + 0.269) < 0.022 && abs(at.x + 0.231) < 0.079;
    if (name || type || number) return smoothstep(0.55, 0.85, stored.r - 0.6 * stored.b);
    return 1.0 - smoothstep(0.03, 0.06, length((stored - GOLD) * vec3(2.5, 1.4, 0.35)));
}

vec4 coating(Spot spot, vec3 printed) {
    // The film is wavy from top to bottom, so every lamp shows in several bands. Its grooves
    // split light sideways.
    Film film;
    film.lean = vec2(0.07 * spot.at.x, 0.3 * sin(20.0 * spot.at.y) + 0.3 * spot.at.x);
    film.across = 0.15;
    film.spacing = 1.25;
    film.smear = 0.28;
    film.focus = 0.12;
    film.white = 0.4;
    float bare = smoothstep(0.3, 0.8, printed.b);
    vec3 haze = shine(spot, vec2(0.1, 0.07) * spot.at, 0.45);
    vec3 light = 2.0 * rainbow(spot, film) + 0.3 * haze * vec3(0.8, 0.9, 1.1);
    light *= mix(through(printed), vec3(0.8), bare);
    light += 0.8 * varnish(spot, 0.05 * spot.at) + 0.03;
    float kept = mix(0.52, 0.25, bare);

    // The gold is round along its edges, and its surface is like the peel of an orange.
    const vec2 STEP = vec2(0.0028, 0.0);
    vec2 slope = vec2(raised(spot.at + STEP.xy) - raised(spot.at - STEP.xy),
                      raised(spot.at + STEP.yx) - raised(spot.at - STEP.yx));
    vec2 lean = vec2(0.16, 0.10) * spot.at - 0.16 * visible(300.0) * slope;
    vec2 peel = 60.0 * turned(spot.at, 0.6);
    lean += 0.02 * visible(60.0) * (vec2(noise(peel, 7u), noise(peel, 8u)) - 0.5);
    // A mirror has no colour of its own. Where it shows nothing bright, it is nearly black, but
    // round edges, and so all thin lines and letters, always catch some light.
    vec3 mirror = 4.0 * shine(spot, lean, 0.05) + 0.25 * haze + 0.3 * min(length(slope), 1.0);
    vec4 gold = vec4(mirror * vec3(1.0, 0.65, 0.26), 0.03);
    return mix(vec4(light, kept), gold, raised(spot.at));
}
