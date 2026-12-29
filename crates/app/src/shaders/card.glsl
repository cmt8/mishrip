// What the app says about a card. Both shaders need it.
layout(std140) uniform Slab {
    vec4 area;    // the part of the window to paint: left, top, right, bottom, in points
    vec2 window;
    float dot_size; // of the screen, in points
    float time;
    mat3 turn;    // from the card's own directions to those of the world
    vec3 center;
    float height;
    float corner; // radius, in heights of the card
    float opacity;
    float lit;    // 0 when it lies there untouched, 1 in the hand
    float seed;
    vec4 hand;    // the lamp there: where it is, in heights, and how bright
    vec4 glow;    // light from under the card, and how far it reaches in heights of the card
    float beams;  // how much of that comes in beams
    float dark;   // how dark its shadow is, from 0 to 1
    float gloss;  // how well its clear coat reflects, from 0 for dull cards to 1
    float thick;  // in heights of the card; more than CARD for a pile of them
    float border; // how light the cards in a pile are along their edges, from 0 to 1
    float artist; // where the line that names the artist begins, in heights above the middle
    vec4 plate;   // with the number of a serialized card: its middle and half of its size
};
