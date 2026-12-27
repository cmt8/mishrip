// Double rainbow foil, on serialized cards: a film that stretches every lamp into an upright
// column as high as the card, and runs through all the colours along it.

vec4 coating(Spot spot, vec3 printed) {
    float fibres = noise(spot.at * vec2(330.0, 5.0), 1u) - 0.5;
    vec2 lean = vec2(0.09, 0.03) * spot.at + vec2(0.035 * fibres * visible(330.0), 0.0);
    vec3 facing = leaning(spot, lean);
    vec3 columns = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        Lamp lamp = lamp(i, hand);
        vec3 both = normalize(lamp.at - spot.place) + spot.to_eye;
        both -= facing * dot(both, facing);
        float off = dot(both, spot.right);
        float height = dot(both, spot.up);
        // The column itself, and a second one that is split off to each side.
        float beside = abs(off) - 0.30;
        float core = exp(-off * off * 520.0) + 0.12 * exp(-off * off * 70.0);
        float second = 0.22 * exp(-beside * beside * 420.0);
        vec3 hues = vec3(0.0, 0.33, 0.67) + 0.34 * float(i) - 1.15 * height;
        vec3 first_colours = 0.5 + 0.5 * cos(6.2832 * hues);
        vec3 second_colours = 0.5 + 0.5 * cos(6.2832 * (hues + 0.45));
        columns += lamp.colour * lamp.colour * (core * (first_colours * first_colours + 0.10)
            + second * second_colours * second_colours);
    }
    vec3 light = 5.0 * columns * (0.05 + 0.95 * pow(printed, vec3(0.7)));
    light += 0.10 * shine(spot, lean, 0.12);
    return vec4(light, 0.74);
}
