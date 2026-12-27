// Plain card: varnish with a satin gloss.

vec4 coating(Spot spot, vec3 printed) {
    vec2 lean = 0.05 * spot.at + 0.016 * grain(spot.at, 420.0);
    float grazing = 1.0 - max(dot(spot.facing, spot.to_eye), 0.0);
    float strength = 0.16 + 0.9 * pow(grazing, 4.0);
    return vec4(shine(spot, lean, 0.17) * strength * lit, 1.0);
}
