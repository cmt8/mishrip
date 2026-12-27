// What the app says about the table. Both shaders need it.
layout(std140) uniform Table {
    vec4 area;      // the part of the window to paint: left, top, right, bottom, in points
    vec2 window;
    float dot_size; // of the screen, in points
    float time;
    vec4 hand;      // the lamp in the player's hand: where it is, in heights, and how bright
    vec4 lit;       // the colour of the mat in the light, as stored
    vec4 dark;      // and away from it
    vec4 ink;       // of the lines printed on it
};
