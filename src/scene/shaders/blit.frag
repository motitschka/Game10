// The small picture at the window's size in whole pixels, with an ink line of one small pixel round
// everything whose edge number is clearly higher than that of what is behind it. The window's first
// row is its highest, so this picture is drawn upside down.
uniform sampler2D small, small_depth;
uniform float pixel, height;
const vec3 INK = vec3(.16, .05, .24);
out vec4 o;
void main() {
    ivec2 p = ivec2(vec2(gl_FragCoord.x, height - gl_FragCoord.y) / pixel), last = textureSize(small, 0) - 1;
    vec4 c = texelFetch(small, p, 0);
    float depth = texelFetch(small_depth, p, 0).r;
    for (int i = 0; i < 4; i++) {
        ivec2 q = clamp(p + ivec2((i - 1) % 2, (i - 2) % 2), ivec2(0), last);
        if (texelFetch(small, q, 0).a > c.a + .1 && texelFetch(small_depth, q, 0).r < depth) {
            c.rgb = INK;
            break;
        }
    }
    o = vec4(c.rgb, 1);
}
