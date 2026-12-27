// Plain card: nothing but varnish, with a satin gloss.

vec4 coating(Spot spot, vec3 printed) {
    vec2 lean = 0.05 * spot.at + 0.02 * grain(spot.at, 420.0);
    float grazing = 1.0 - max(dot(spot.facing, spot.to_eye), 0.0);
    return vec4(varnish(spot, lean) * (1.0 + 5.0 * pow(grazing, 4.0)) * lit, 1.0);
}
