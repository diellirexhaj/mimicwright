in vec3 w_at;
in vec3 w_normal;
in vec3 own;
in vec3 own_normal;
flat in vec4 v_what;
flat in vec4 v_cut;
flat in vec3 cut_normal;
flat in vec3 wedge_x;
flat in vec3 wedge_y;
uniform vec3 eye;
uniform vec4 paint[MATS * 2];
uniform mat4 key_view;
uniform mat4 sky_view;
uniform sampler2DShadow key_map;
uniform sampler2DShadow sky_map;
uniform sampler2D screen;
uniform vec3 key_dir;
uniform vec3 sky_dir;
uniform vec3 key_color;
uniform float dim;
uniform float live;
out vec4 o;

const float PI = 3.14159265;

float noise(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float n = dot(i, vec3(1.0, 57.0, 113.0));
    #define H(v) fract(sin(v) * 43758.5453)
    return mix(mix(mix(H(n), H(n + 1.0), f.x), mix(H(n + 57.0), H(n + 58.0), f.x), f.y),
               mix(mix(H(n + 113.0), H(n + 114.0), f.x), mix(H(n + 170.0), H(n + 171.0), f.x), f.y), f.z);
}
float fbm(vec3 p) { return noise(p) * 0.5 + noise(p * 2.03) * 0.25 + noise(p * 4.1) * 0.125 + noise(p * 8.2) * 0.0625; }

// A studio: a large soft box above, a warm strip on the left, a cold one behind.
float box(vec3 d, vec3 n, vec3 x, vec2 size, float soft) {
    float c = dot(d, n);
    if (c <= 0.0) return 0.0;
    vec3 y = cross(n, x);
    vec2 p = vec2(dot(d, x), dot(d, y)) / c;
    vec2 e = smoothstep(size + soft, size - soft, abs(p));
    return e.x * e.y;
}
vec3 studio(vec3 d, float rough) {
    float s = 0.03 + rough * 0.9;
    vec3 c = mix(vec3(0.030, 0.028, 0.027), vec3(0.120, 0.128, 0.140), smoothstep(-0.25, 0.9, d.z));
    // The bench throws warm light back.
    c = mix(c, vec3(0.135, 0.092, 0.060), smoothstep(0.05, -0.5, d.z));
    float k = 1.0 / (1.0 + rough * 1.5);
    c += vec3(1.00, 0.97, 0.92) * 3.4 * k * box(d, normalize(vec3(0.25, -0.35, 0.9)), normalize(vec3(1.0, 0.0, -0.28)), vec2(0.52, 0.30), s);
    c += vec3(1.00, 0.80, 0.58) * 2.6 * k * box(d, normalize(vec3(-0.85, -0.55, 0.35)), normalize(vec3(0.55, -0.85, 0.0)), vec2(0.16, 0.75), s);
    c += vec3(0.55, 0.75, 1.00) * 3.0 * k * box(d, normalize(vec3(0.75, 0.75, 0.42)), normalize(vec3(0.7, -0.7, 0.0)), vec2(0.13, 0.62), s);
    c += vec3(0.9, 0.95, 1.0) * 1.1 * k * box(d, normalize(vec3(0.95, -0.55, 0.16)), normalize(vec3(0.5, 0.85, 0.0)), vec2(0.10, 0.5), s);
    return c;
}

float shade(sampler2DShadow map, mat4 view, vec3 n, vec3 l, float wide) {
    float slope = 1.0 - max(dot(n, l), 0.0);
    vec4 q = view * vec4(w_at + n * (0.0006 + 0.0016 * slope), 1.0);
    vec3 p = q.xyz * 0.5 + 0.5;
    if (any(lessThan(p.xy, vec2(0.0))) || any(greaterThan(p.xy, vec2(1.0)))) return 1.0;
    p.z -= 0.00035;
    vec2 px = wide / vec2(textureSize(map, 0));
    float a = 6.2831853 * hash(gl_FragCoord.xy + seed);
    float s = 0.0;
    for (int i = 0; i < 6; i++) {
        float r = sqrt((float(i) + 0.5) / 6.0), b = a + float(i) * 2.399963;
        s += texture(map, vec3(p.xy + vec2(cos(b), sin(b)) * r * px, p.z));
    }
    return s / 6.0;
}

float ggx(float nh, float a) { float d = nh * nh * (a * a - 1.0) + 1.0; return a * a / (PI * d * d); }
float smith(float x, float a) { return 2.0 * x / (x + sqrt(a * a + (1.0 - a * a) * x * x)); }

float line(float x, float every, float width) {
    float d = abs(mod(x + every * 0.5, every) - every * 0.5);
    float w = fwidth(x);
    return smoothstep(width + w, max(width - w, 0.0), d) * clamp(width * 3.0 / max(w, 1e-6), 0.0, 1.0);
}

void main() {
    if (gone(own, v_what, v_cut, gl_FragCoord.xy)) discard;
    int m = int(v_what.x + 0.5);
    if (m == 37) {
        // The dark workshop behind: a soft pool of light on a plain wall.
        vec3 d = normalize(w_at - vec3(0.2, 0.0, 0.2));
        float t = atan(d.y, d.x);
        vec3 c = vec3(0.007, 0.009, 0.012) + vec3(0.040, 0.030, 0.022) * exp(-pow((d.z - 0.10) * 2.4, 2.0)) * (0.65 + 0.35 * sin(t * 2.0 + 1.9));
        c += vec3(0.004, 0.018, 0.026) * exp(-pow((d.z - 0.35) * 2.2, 2.0)) * (0.5 + 0.5 * sin(t * 3.0));
        o = vec4(c * dim, 1.0);
        return;
    }
    vec3 v = normalize(eye - w_at);
    vec3 n = normalize(w_normal);
    vec4 a = paint[m * 2], b = paint[m * 2 + 1];
    vec3 color = a.rgb;
    float metal = a.a, rough = b.x, coat = b.y, glow = b.z;
    int kind = int(b.w + 0.5);
    vec3 emit = vec3(0.0);
    vec3 up = abs(own_normal);
    bool section = !gl_FrontFacing && v_what.w > 0.5;
    if (section) {
        // The inside of a wall that was cut: flat, in the colour of a drawing.
        if (v_what.w > 1.5) n = normalize(cut_normal);
        else {
            float e = atan(own.y, own.x) - v_cut.x;
            e = mod(e + PI, 2.0 * PI) - PI;
            float t = v_cut.x + sign(e) * v_cut.y;
            n = normalize(-sign(e) * (-sin(t) * wedge_x + cos(t) * wedge_y));
        }
        if (dot(n, v) < 0.0) n = -n;
        color = vec3(0.86, 0.19, 0.035);
        metal = 0.0; rough = 0.55; coat = 0.0; glow = 0.0;
        emit = color * 0.10;
        kind = 0;
    } else if (!gl_FrontFacing) n = -n;
    if (kind == 1) {            // powder coat
        float g = noise(own * 2600.0) - 0.5;
        n = normalize(n + 0.045 * vec3(g, noise(own * 2600.0 + 7.0) - 0.5, noise(own * 2600.0 + 19.0) - 0.5) * live);
        color *= 0.97 + 0.05 * fbm(own * 60.0);
    } else if (kind == 2) {     // brushed or turned metal
        float g = up.z > 0.7 ? noise(vec3(length(own.xy) * 9000.0, 0.0, 0.0)) : noise(vec3(own.z * 9000.0, atan(own.y, own.x) * 3.0, 0.0));
        rough *= 0.75 + 0.55 * g;
        color *= 0.90 + 0.14 * g;
    } else if (kind == 3 || kind == 4) {     // wood
        vec3 p = own;
        float which = floor((w_at.y + 0.669) / 0.098);
        p.x += which * 3.7 + 0.2 * noise(vec3(which * 5.0));
        float rings = fbm(vec3(p.x * 1.6, p.y * 26.0 + which * 9.0, p.z * 26.0));
        float grain = noise(vec3(p.x * 40.0, p.y * 900.0, p.z * 900.0));
        float band = 0.5 + 0.5 * sin(rings * 34.0 + p.y * 60.0);
        color *= (0.74 + 0.36 * band) * (0.86 + 0.24 * grain) * (0.86 + 0.28 * noise(vec3(which * 13.1)));
        rough = 0.42 + 0.22 * grain;
        n = normalize(n + vec3(0.0, (grain - 0.5) * 0.05, 0.0));
    } else if (kind == 5 && own_normal.z > 0.7) {     // cutting mat
        vec2 q = w_at.xy - vec2(0.405, 0.0);
        float fine = max(line(q.x, 0.01, 0.00010), line(q.y, 0.01, 0.00010));
        float bold = max(line(q.x, 0.05, 0.00026), line(q.y, 0.05, 0.00026));
        vec2 e = vec2(0.25, 0.42) - abs(q);
        float in_it = step(0.0, min(e.x, e.y));
        float frame = smoothstep(0.0009, 0.0004, abs(min(e.x, e.y)));
        color = mix(color, vec3(0.46, 0.56, 0.53), clamp((fine * 0.22 + bold * 0.55) * in_it + frame * 0.7, 0.0, 0.8));
        color *= 0.92 + 0.14 * fbm(w_at * 90.0);
    } else if (kind == 6 && up.y > 0.7) {     // perforated wall
        vec2 q = mod(own.xz + 0.0125, 0.025) - 0.0125;
        float hole = smoothstep(0.0034, 0.0028, length(q));
        color = mix(color * (0.92 + 0.12 * fbm(own * 14.0)), vec3(0.004), hole);
        rough = mix(rough, 1.0, hole);
    } else if (kind == 7 && up.z > 0.7) {     // circuit board
        vec2 q = own.xy * 1400.0;
        vec2 c = floor(q / 3.0);
        float h = hash(c + 3.0);
        vec2 f = fract(q / 3.0) - 0.5;
        float t = h < 0.34 ? abs(f.x) : h < 0.68 ? abs(f.y) : h < 0.84 ? abs(f.x + f.y) * 0.7 : abs(f.x - f.y) * 0.7;
        float w = fwidth(q.x) / 3.0;
        color = mix(color, color * 2.6 + vec3(0.0, 0.012, 0.012), smoothstep(0.13 + w, 0.13 - w, t) * clamp(0.5 / (w * 4.0 + 0.5), 0.0, 1.0));
    } else if (kind == 8) {     // screen of the instrument
        vec2 uv = vec2(own.x / 0.209 + 0.5, 0.5 - own.y / 0.143);
        emit = texture(screen, uv).rgb * 1.5;
    } else if (kind == 9) {     // rubber glove
        n = normalize(n + 0.10 * vec3(noise(w_at * 900.0) - 0.5, noise(w_at * 900.0 + 5.0) - 0.5, noise(w_at * 900.0 + 9.0) - 0.5));
        color *= 0.90 + 0.18 * fbm(w_at * 120.0);
        // Light goes a bit through thin rubber.
        emit = color * 0.10 * pow(clamp(1.0 - dot(n, v), 0.0, 1.0), 2.0);
    } else if (kind == 10) {    // paper with a sketch
        vec2 q = own.xy;
        float ink = line(q.y, 0.0072, 0.00012) * 0.35;
        vec2 g = q - vec2(0.020, 0.030);
        float r = length(g), t = atan(g.y, g.x);
        float outline = 0.030 + 0.0022 * clamp(sin(t * 18.0) * 3.0, -1.0, 1.0);
        ink = max(ink, smoothstep(0.0008, 0.0003, abs(r - outline)) * 0.85);
        ink = max(ink, smoothstep(0.0007, 0.0003, abs(r - 0.011)) * 0.85);
        ink = max(ink, smoothstep(0.0006, 0.0002, abs(g.y)) * step(r, 0.042) * step(0.4, fract(g.x * 160.0)) * 0.7);
        color = mix(color, vec3(0.05, 0.08, 0.20), ink);
    } else if (kind == 11) {    // cloth
        float c = sin(w_at.x * 4200.0 + w_at.z * 2600.0) * sin(w_at.y * 4200.0 - w_at.z * 2600.0);
        color *= 0.86 + 0.16 * c + 0.12 * fbm(w_at * 70.0);
    } else if (kind == 12) {    // printed can
        float t = atan(own.y, own.x);
        float wave = own.z - 0.054 - 0.013 * sin(t * 2.0 + 0.6);
        color = mix(color, vec3(0.86, 0.84, 0.80), smoothstep(0.0072, 0.0066, abs(wave)));
        color = mix(color, vec3(0.92, 0.55, 0.05), smoothstep(0.0016, 0.0011, abs(wave - 0.0105)));
    } else if (kind == 13) {    // sheets
        rough *= 0.9 + 0.3 * noise(own * 700.0);
    }
    vec3 r = reflect(-v, n);
    float nv = clamp(dot(n, v), 0.02, 1.0);
    float al = max(rough * rough, 0.004);
    vec3 f0 = mix(vec3(0.04), color, metal);
    vec3 dark = color * (1.0 - metal);
    float key = shade(key_map, key_view, n, key_dir, live > 0.5 ? 2.2 : 1.2);
    float sky = shade(sky_map, sky_view, n, sky_dir, live > 0.5 ? 14.0 : 3.0);
    // The lamp.
    vec3 h = normalize(v + key_dir);
    float nl = max(dot(n, key_dir), 0.0), nh = clamp(dot(n, h), 0.0, 1.0);
    vec3 f = f0 + (1.0 - f0) * pow(clamp(1.0 - dot(v, h), 0.0, 1.0), 5.0);
    vec3 lit = (dark / PI + f * ggx(nh, max(al, 0.02)) * smith(nl, al) * smith(nv, al) / (4.0 * max(nl, 0.05) * nv)) * key_color * nl * key;
    // One direction of the sky for every sample. Together they become soft light with real shade.
    vec3 from = mix(vec3(0.62, 0.66, 0.74), vec3(1.0, 0.98, 0.95), sky_dir.z) * 0.80;
    lit += dark * from * 2.0 * max(dot(n, sky_dir), 0.0) * sky;
    float open = mix(0.30, 1.0, sky);
    lit += dark * (vec3(0.105, 0.078, 0.056) * (0.6 - 0.4 * n.z) + 0.045) * (0.35 + 0.65 * sky);
    // Mirror of the studio.
    vec3 fr = f0 + (max(vec3(1.0 - rough), f0) - f0) * pow(1.0 - nv, 5.0);
    lit += fr * studio(r, rough) * open;
    if (coat > 0.0) {
        float fc = (0.04 + 0.96 * pow(1.0 - nv, 5.0)) * coat;
        lit = lit * (1.0 - fc) + fc * studio(r, 0.03) * open;
        lit += coat * ggx(nh, 0.03) * 0.04 / (4.0 * nv + 0.1) * key_color * nl * key;
    }
    emit += color * glow;
    // What is chosen shines a little at its edges.
    emit += vec3(0.05, 0.85, 1.0) * v_what.y * (0.10 + 0.9 * pow(1.0 - nv, 2.5));
    vec3 c = (lit + emit) * dim;
    o = vec4(c, 1.0);
}
