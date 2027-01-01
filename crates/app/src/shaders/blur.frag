in vec2 uv;
uniform sampler2D from;
uniform vec2 way;
uniform float first;
uniform float weight;
out vec4 o;
void main() {
    vec3 s = vec3(0.0);
    float all = 0.0;
    for (int i = -8; i <= 8; i++) {
        float w = exp(-float(i * i) / 24.0);
        vec3 c = texture(from, uv + way * float(i)).rgb * weight;
        if (first > 0.5) c = min(max(c - 1.25, 0.0), 12.0);
        s += c * w;
        all += w;
    }
    o = vec4(s / all, 1.0);
}
