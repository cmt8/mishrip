// Covers a part of the window.

out vec2 v_mat;

void main() {
    vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    vec2 at = mix(area.xy, area.zw, corner);
    v_mat = vec2(at.x - 0.5 * window.x, 0.5 * window.y - at.y);
    gl_Position = vec4(2.0 * v_mat / window, 0.0, 1.0);
}
