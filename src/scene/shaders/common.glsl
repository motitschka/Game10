#version 330 core
// An ordered 4x4 pattern: soft steps between two colours in whole pixels.
float bayer(vec2 p) {
    ivec2 i = ivec2(p) & 3;
    int k = i.x ^ i.y;
    return (float(((k & 1) << 3) | ((i.y & 1) << 2) | (k & 2) | ((i.y & 2) >> 1)) + .5) / 16.;
}
float hash(vec2 p) { return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5); }
