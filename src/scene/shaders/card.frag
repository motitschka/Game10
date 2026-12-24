// A cover at the window's own resolution, hidden by what is before it in the small picture.
in vec2 uv;
uniform sampler2D cover, small_depth;
uniform float pixel, height, border;
out vec4 o;
void main() {
    ivec2 p = ivec2(vec2(gl_FragCoord.x, height - gl_FragCoord.y) / pixel);
    float z = texelFetch(small_depth, p, 0).r * 2. - 1.;
    float before = 2. * NEAR * FAR / (FAR + NEAR - z * (FAR - NEAR));
    if (before < 1. / gl_FragCoord.w * .965) discard;
    vec2 outer = (.5 - abs(uv - .5)) / fwidth(uv);
    vec2 b = vec2(border * 1.5, border), t = (uv - b) / (1. - 2. * b);
    vec2 inner = (.5 - abs(t - .5)) / fwidth(t), size = vec2(textureSize(cover, 0));
    float level = log2(max(length(dFdx(t) * size), length(dFdy(t) * size))) - .35;
    vec3 c = textureLod(cover, clamp(t, 0., 1.), max(0., level)).rgb;
    c = mix(vec3(1), c, clamp(min(inner.x, inner.y) + .5, 0., 1.));
    o = vec4(c, clamp(min(outer.x, outer.y) + .5, 0., 1.));
}
