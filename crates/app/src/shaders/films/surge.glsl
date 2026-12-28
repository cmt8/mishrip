// Surge foil: slanting strokes of rainbow, like wind that brushes over a meadow. They are where
// the grooves of the film turn towards a lamp.

float whiteness(vec3 light) {
    return min(light.r, min(light.g, light.b));
}

vec4 coating(Spot spot, vec3 printed) {
    const float SLANT = 0.72; // of the strokes, in radians
    // Every card is cut from another place of the film.
    vec2 cut = 64.0 * random2(vec2(seed, 0.0), 81u);
    vec2 along = turned(spot.at, SLANT);
    along.y += 0.05 * (noise(vec2(3.0, 5.0) * along + cut, 82u) - 0.5);
    float turn = 0.4 * noise(vec2(2.0, 9.0) * along + cut, 83u) - 0.5;
    turn += 0.6 * noise(vec2(4.2, 26.0) * along + cut, 84u);
    turn += 0.3 * visible(90.0) * (noise(vec2(15.0, 90.0) * along + cut, 85u) - 0.5);

    Film film;
    film.lean = 0.05 * spot.at;
    film.across = SLANT + 2.1 + 3.0 * turn;
    film.spacing = 1.15;
    film.smear = 0.13;
    film.focus = 0.10;
    film.white = 0.2;
    vec3 flash = rainbow(spot, film);
    flash *= smoothstep(0.05, 0.5, max(flash.r, max(flash.g, flash.b)));
    // In between there is a dim sheen like satin.
    film.smear = 0.30;
    film.focus = 0.30;
    film.white = 0.4;
    vec3 satin = rainbow(spot, film);

    // White that belongs to the picture, like the numbers behind the heroes of Final Fantasy, is
    // painted on the film and stays plain. So are white names, but not a white bar behind one,
    // and further down everything shines.
    float white = smoothstep(0.72, 0.95, whiteness(printed)) * step(-0.055, spot.at.y);
    float bar = whiteness(ink(vec2(-0.305, 0.425)));
    if (bar > 0.6 && abs(spot.at.y - 0.425) < 0.038) white = 0.0;

    vec3 clear = through(printed);
    vec3 light = (8.0 * flash + 1.8 * satin) * clear * clear * (1.0 - 0.9 * white);
    light *= 1.0 + 0.7 * grain(spot.at, 600.0).x;
    light += 0.8 * varnish(spot, film.lean);
    float bright = dot(printed, vec3(0.3, 0.5, 0.2));
    return vec4(light, 1.0 - (0.45 - 0.3 * white) * smoothstep(0.03, 0.45, bright));
}
