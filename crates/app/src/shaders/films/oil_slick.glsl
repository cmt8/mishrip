// Oil slick raised foil: thick black lacquer on top of an ordinary foil card. It stays deep
// black while the rest shimmers, and mirrors lamps sharply where the rest turns a soft grey.

// How much of this point is lacquer. All of it is pure black in the picture, unlike the dark
// brown around the text box.
float raised(vec2 at) {
    vec3 stored = to_stored(ink(at));
    return 1.0 - smoothstep(0.04, 0.07, max(stored.r, max(stored.g, stored.b)));
}

vec4 coating(Spot spot, vec3 printed) {
    // No card is quite flat.
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 light = 0.95 * iris(spot, lean, 0.9, 0.7);
    light = mix(vec3(dot(light, vec3(0.33))), light, 0.75);
    // Light ink lets all of it through, black next to nothing.
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    light *= 0.004 + 0.996 * pow(printed, vec3(0.85));
    light += 0.8 * varnish(spot, lean);
    float kept = 1.0 - 0.32 * smoothstep(0.05, 0.8, bright);

    // The shadows in the text box and around the two lines below it are only printed. Next to
    // the first line there is still the raised edge of the box with power and toughness.
    float text = outside(spot.at - vec2(0.001, -0.275), vec2(0.304, 0.147), 0.0);
    float lines = spot.at.x < 0.194 ? -0.432 : -0.449;
    if (text < 0.0 || spot.at.y < lines) return vec4(light, kept);

    // It is round along its edges, and its surface is like the peel of an orange.
    const vec2 STEP = vec2(0.0028, 0.0);
    vec2 slope = vec2(raised(spot.at + STEP.xy) - raised(spot.at - STEP.xy),
                      raised(spot.at + STEP.yx) - raised(spot.at - STEP.yx));
    lean = vec2(0.16, 0.10) * spot.at - 0.16 * visible(300.0) * slope;
    vec2 peel = 60.0 * turned(spot.at, 0.6);
    lean += 0.015 * visible(60.0) * (vec2(noise(peel, 7u), noise(peel, 8u)) - 0.5);
    vec3 gloss = shine(spot, lean, 0.03);
    gloss *= 6.0 * dot(gloss, vec3(0.33));
    return mix(vec4(light, kept), vec4(gloss, 1.0), raised(spot.at));
}
