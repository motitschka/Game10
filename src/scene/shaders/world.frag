in vec3 at, col;
flat in int mat;
out vec4 o; // the alpha is the edge number that blit.frag draws the ink line by
uniform vec3 eye, sun, tile_a, tile_b, sea, haze, white, foam, things;
uniform vec4 island; // where it is, and its radius
uniform vec4 tint;
uniform float time, edge, evening;
uniform vec4 shores[SHORES]; // the islands in the water: where they are, and their radii
uniform int shore_count;
uniform float open_sea; // 1 = the water goes on to the horizon
uniform float shadow;   // 1 = draws the shark's shadow

// 1 where a tile with the number h carries its fossil: an ammonite or a footprint. f is the spot on
// the tile, from its middle.
float fossil(vec2 f, float h) {
    float g = h * 57., k = 0.;
    f = mat2(cos(g), -sin(g), sin(g), cos(g)) * f;
    if (h > .83) {
        float l = length(f), s = fract(log(max(l, .03)) * 1.45 - atan(f.y, f.x) / 6.2832);
        return l < .36 && l > .035 && s < .42 ? 1. : 0.;
    }
    if (length((f - vec2(0, -.12)) / vec2(.11, .14)) < 1.) k = 1.;
    for (int i = -1; i < 2; i++) {
        vec2 d = normalize(vec2(float(i) * .62, 1.)), p = f - vec2(float(i) * .05, -.04);
        float m = clamp(dot(p, d), 0., .34);
        if (length(p - d * m) < .062 - .09 * m) k = 1.;
    }
    return k;
}

vec3 floor_tiles() {
    vec2 q = at.xz - island.xz;
    float r = length(q) / island.w;
    q = mat2(.82, -.57, .57, .82) * q / .86;
    vec3 c = mod(floor(q.x) + floor(q.y), 2.) < .5 ? tile_a : tile_b;
    float h = hash(floor(q) + 13.);
    if (h > .72 && r < .86) c = mix(c, tile_b * .72, fossil(fract(q) - .5, h) * .62);
    return mix(c, white, smoothstep(.5, .96, r));
}

// A foam edge, a thin second line, then the sea's colour that runs out into the haze.
vec3 water() {
    vec2 q = vec2(0);
    float e = 1e3; // how far it is to the nearest shore
    for (int i = 0; i < shore_count; i++) {
        vec2 k = at.xz - shores[i].xz;
        float l = length(k) - shores[i].w;
        if (l < e) {
            e = l;
            q = k;
        }
    }
    float w = .5 + .5 * sin(atan(q.y, q.x) * 9. + sin(time * .7) * 2.);
    vec3 c = mix(sea, mix(sea, white, .45), step(bayer(gl_FragCoord.xy) * .98, smoothstep(.4, 2.4, e)));
    c = mix(c, haze, smoothstep(1.8, open_sea > .5 ? 9. : 4., e));
    if (e < .14 + .13 * w || abs(e - .62 - .12 * w - .1 * sin(time * 1.1)) < .035) c = foam;
    vec2 g = vec2(floor(at.x * 1.6 + floor(at.z * 5.) * .37), floor(at.z * 5.));
    if (hash(g) > .93 && sin(time * 1.4 + hash(g + 3.) * 6.3) > .2) c = foam;
    return c;
}

void main() {
    float d = distance(eye, at), away = smoothstep(20., 60., d);
    if (shadow > .5) {
        float r = length(at.xz - island.xz) / island.w;
        if (r > .98) discard;
        o = vec4(tile_b * .62, .62 * (1. - smoothstep(.55, .95, r)));
        return;
    }
    vec3 n = normalize(cross(dFdx(at), dFdy(at))), v = normalize(eye - at), c = col;
    if (dot(n, v) < 0.) n = -n;
    if (mat == 1) {
        c = floor_tiles();
    } else if (mat == 2) {
        c = mix(white, tile_b, .45) * (.9 + .1 * n.y);
        c = mix(c, sea, (1. - smoothstep(-.7, -.25, at.y - island.y)) * .7);
    } else if (mat == 3) {
        o = vec4(mix(water(), haze, away), .84);
        return;
    } else if (mat == 4) {
        // Dissolves in the distance, where there is only sky behind it.
        if (away > bayer(gl_FragCoord.xy)) discard;
        float k = floor(atan(at.x - island.x, at.z - island.z) * island.w * 5.);
        float y = fract(at.y * .16 + time * (.5 + .4 * hash(vec2(k, 1.))) + hash(vec2(k, 2.)));
        c = mix(sea, white, y < .55 ? .82 : .62);
        o = vec4(mix(c, haze, 1. - smoothstep(-9., 0., at.y - island.y)), 0);
        return;
    } else {
        // Two tones with a short soft step, a little light from below and round the rim.
        float l = dot(n, sun), k = smoothstep(-.02, .2, l);
        c *= mix(vec3(.60, .58, .80), vec3(.94) + .12 * l, k);
        c += vec3(.05, .10, .12) * max(0., -n.y) + .10 * pow(1. - max(dot(n, v), 0.), 3.) * k;
        // The handheld keeps some light of its own in the evening.
        c *= edge > .9 ? mix(things, vec3(1), .75) : things;
    }
    c = mix(c, tint.rgb, tint.a);
    o = vec4(mix(c, haze, away), edge);
}
