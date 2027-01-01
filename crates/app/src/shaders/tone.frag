in vec2 uv;
uniform sampler2D sum;
uniform sampler2D bloom;
uniform float weight;
uniform float exposure;
uniform float grain;
out vec4 o;
float hash1(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// Filmic curve after Hill and Narkowicz.
vec3 film(vec3 x) {
    x = mat3(0.59719, 0.07600, 0.02840, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777) * x;
    x = (x * (x + 0.0245786) - 0.000090537) / (x * (0.983729 * x + 0.4329510) + 0.238081);
    return clamp(mat3(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602) * x, 0.0, 1.0);
}
void main() {
    vec3 c = texture(sum, uv).rgb * weight + texture(bloom, uv).rgb * 0.16;
    vec2 q = uv - 0.5;
    c *= exposure * (1.0 - 0.55 * dot(q, q));
    c = film(c * 1.55);
    c = mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
    c += (hash1(gl_FragCoord.xy) - 0.5) / 255.0 * grain;
    o = vec4(c, 1.0);
}
