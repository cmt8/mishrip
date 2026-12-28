// Signed by hand: traditional foil with a panel of bare silver for an autograph, which is still
// missing in Scryfall's pictures. The person above it is printed without any foil.

vec4 coating(Spot spot, vec3 printed) {
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 film = iris(spot, lean, 0.9, 0.7);
    film = mix(vec3(dot(film, vec3(0.33))), film, 0.75);

    // Everybody stands a bit differently. So there is no outline, but the foil fades towards
    // the middle, where all of them have their head and shoulders.
    float head = length((spot.at - vec2(-0.03, 0.24)) / vec2(0.16, 0.19));
    float body = length((spot.at - vec2(-0.01, -0.07)) / vec2(0.31, 0.21));
    float person = 1.0 - smoothstep(0.65, 1.15, min(head, body));

    // Light ink lets all of it through, black next to nothing.
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    vec3 light = 0.9 * film * (0.004 + 0.996 * pow(printed, vec3(0.85))) * (1.0 - 0.85 * person);
    light += 0.8 * varnish(spot, lean);
    float kept = 1.0 - 0.32 * smoothstep(0.05, 0.8, bright) * (1.0 - person);

    // The panel has the same place on all of these cards. Dark ink on it covers the silver.
    vec2 past = abs(spot.at - vec2(-0.001, -0.2364)) - vec2(0.3098, 0.0777);
    float bare = 1.0 - smoothstep(-0.0008, 0.0008, max(past.x, past.y));
    bare *= smoothstep(0.02, 0.12, min(printed.r, min(printed.g, printed.b)));
    // Without ink on it the film is grey, with one upright band of colours below each lamp.
    vec3 band = rainbow(spot, Film(lean, 0.15, 0.9, 0.45, 0.12, 0.8));
    vec3 silver = 0.7 * band + 0.4 * shine(spot, lean, 0.42);
    return mix(vec4(light, kept), vec4(silver, 0.42), bare);
}
