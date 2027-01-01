// Double rainbow foil on serialized cards. One smooth film splits a lamp into two
// spectra. Rocking the card moves the bands across the print together.

vec4 coating(Spot spot, vec3 printed) {
    vec2 lean = vec2(0.07, 0.04) * spot.at;
    vec3 facing = leaning(spot, lean);
    vec3 across = normalize(spot.right - facing * dot(spot.right, facing));
    vec3 along = cross(facing, across);
    vec3 bands = vec3(0.0);
    for (int i = 0; i < LAMPS; i++) {
        if (is_off(i, hand)) break;
        Lamp lamp = lamp(i, hand);
        vec3 way = lamp.at - spot.place;
        vec3 both = normalize(way) + spot.to_eye;
        // The first and second diffraction orders. A path difference of two
        // wavelengths gives a second, wider band with a softer reflection.
        float path = 1.74 * abs(dot(both, across));
        vec3 pair = spectrum(path) + 0.62 * spectrum(0.5 * path);
        float off = dot(both, along) / 0.76;
        bands += lamp.colour * lamp.colour * pair * exp(-off * off);
    }
    // Dense black type and opaque white boxes let much less of the foil through.
    vec3 clear = through(printed);
    vec3 light = 2.95 * bands * clear * (0.24 + 0.76 * clear);
    return vec4(light + 0.65 * varnish(spot, lean), 0.82);
}
