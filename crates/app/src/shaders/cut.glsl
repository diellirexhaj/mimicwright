// Shared: what is taken away by the cutaway and the x-ray view.
uniform float seed;
float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
bool gone(vec3 own, vec4 what, vec4 cut, vec2 pixel) {
    if (what.w > 1.5) {
        if (dot(own, cut.xyz) > cut.w) return true;
    } else if (what.w > 0.5) {
        float a = atan(own.y, own.x) - cut.x;
        a = mod(a + 3.14159265, 6.2831853) - 3.14159265;
        if (abs(a) < cut.y) return true;
    }
    if (what.z < 0.999) {
        // Interleaved noise, other for every sample.
        float n = fract(hash(pixel) + seed * 0.61803399);
        if (n > what.z) return true;
    }
    return false;
}
