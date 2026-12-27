// Traditional foil: the whole card on one smooth film with wide rainbows.

vec4 coating(Spot spot, vec3 printed) {
    Film film;
    film.lean = vec2(0.10, 0.05) * spot.at + 0.014 * grain(spot.at, 700.0);
    film.across = 0.30;
    film.spacing = 1.9;
    film.smear = 0.42;
    film.focus = 0.03;
    film.white = 1.5;
    vec3 light = 2.6 * rainbow(spot, film) * through(printed);
    light += 0.14 * shine(spot, 0.06 * spot.at, 0.10);
    return vec4(light, 0.80);
}
