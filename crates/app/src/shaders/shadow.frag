in vec3 own;
flat in vec4 v_what;
flat in vec4 v_cut;
void main() {
    if (v_what.x > 36.5) discard; // the room throws no shadow
    if (gone(own, v_what, v_cut, gl_FragCoord.xy)) discard;
}
