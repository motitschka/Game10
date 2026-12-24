uniform sampler2D clouds, far_land;
uniform mat3 turn;  // the camera's
uniform vec3 focus; // the middle of the picture and the focal length, in small pixels
uniform vec3 top, middle, horizon, cloud, cloud_line, land_shade, land_sun, smoke;
uniform vec3 volcanoes[4];
uniform float time, evening;
uniform float words;     // the share of the picture, from the left, that words lie on
out vec4 o;

const float MOON = -.045; // where it is on the horizon

vec3 stars_and_moon(vec3 c, float el, float ya) {
    vec2 q = vec2(ya * 150., el * 24.), k = floor(q);
    float h = hash(k);
    if (h > .80 && length(fract(q) - .2 - .6 * vec2(hash(k + 5.), hash(k + 9.))) < .10 + .07 * hash(k + 2.))
        c = mix(c, vec3(1., .96, .85), evening * smoothstep(.03, .2, el) * (.6 + .4 * sin(time * 1.7 + h * 90.)));
    vec2 m = vec2((ya - MOON) * 6.2832, el - .262);
    float r = length(m) / .058;
    if (r < 1.35) c = mix(c, vec3(1., .93, .74), evening * .16);
    if (r < 1.) {
        float spot = min(min(length(m - vec2(-.02, .016)) / .017, length(m - vec2(.02, -.012)) / .012),
                         length(m - vec2(-.008, -.03)) / .01);
        c = mix(c, spot < 1. ? vec3(.93, .80, .58) : vec3(1., .95, .80), evening);
    }
    return c;
}

void main() {
    vec3 d = normalize(turn * vec3((gl_FragCoord.xy - focus.xy) / focus.z, -1.));
    float el = asin(clamp(d.y, -1., 1.)), ya = atan(d.x, -d.z) / 6.2832;
    float dither = bayer(gl_FragCoord.xy);
    float g = el + (dither - .5) * .012;
    vec3 c = mix(mix(horizon, middle, smoothstep(.0, .13, g)), top, smoothstep(.10, .29, g));
    if (evening > 0.) c = stars_and_moon(c, el, ya);

    float land = 0.;
    if (el < .5) {
        vec4 k = el > 0. ? textureLod(far_land, vec2(ya, 1. - el / .5), 0.) : vec4(0);
        land = step(.5, k.r);
        for (int i = 0; i < 4; i++) {
            float size = volcanoes[i].z;
            vec2 w = vec2((fract(ya - volcanoes[i].x + .5) - .5) * 6.2832, el - volcanoes[i].y);
            if (abs(w.x) > .4 || w.y < -.05) continue;
            for (int j = 0; j < 6; j++) { // puffs that rise, drift and dissolve
                float q = fract(time * .045 + float(j) / 6.);
                float r = size * (.018 + .062 * q) * (1. - .5 * smoothstep(.75, 1., q));
                vec2 m = w - size * vec2(.02 + .24 * q * q, .012 + .2 * q) - vec2(.012 * sin(float(j) * 2.4), 0);
                if (length(m) >= r) continue;
                land = max(land, .4);
                vec3 lit = m.y > r * .05 - m.x * .5 ? mix(smoke, vec3(1), .35 * (1. - evening)) : smoke;
                c = mix(c, lit, q > .85 ? step(dither, (1. - q) * 6.6) : 1.);
            }
        }
        if (k.r > .5) {
            c = mix(horizon, k.g > .5 ? land_sun : land_shade, smoothstep(-.02, .11, el));
            if (k.b > .5) { // lava, only embers behind words
                float glow = step(.55, hash(floor(vec2(ya * 700., el * 90. - time * 1.3))));
                vec3 l = mix(vec3(1., .45, .12), vec3(1., .82, .25), glow);
                c = mix(c, l, gl_FragCoord.x / focus.x * .5 < words ? .18 : 1.);
            }
        }
    }
    float v = (el + .05) / .8;
    if (v > 0. && land < .3) {
        vec2 a = vec2(ya + time * .0011, v), b = vec2(ya + time * .0004 + .02, v);
        if (texture(clouds, b).b > .5) c = cloud_line;
        if (texture(clouds, a).r > .5)
            c = texture(clouds, a + vec2(-.0035, -.045)).r > .5 ? cloud : mix(cloud, middle, .42);
    }
    o = vec4(c, 0);
}
