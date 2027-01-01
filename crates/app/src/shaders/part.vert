layout(location = 0) in vec3 at;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 row0;
layout(location = 3) in vec4 row1;
layout(location = 4) in vec4 row2;
layout(location = 5) in vec4 what;   // material, highlight, solidity, kind of cut
layout(location = 6) in vec4 cut;
uniform mat4 view;
out vec3 w_at;
out vec3 w_normal;
out vec3 own;
out vec3 own_normal;
flat out vec4 v_what;
flat out vec4 v_cut;
flat out vec3 cut_normal;
flat out vec3 wedge_x;
flat out vec3 wedge_y;
void main() {
    vec4 p = vec4(at, 1.0);
    w_at = vec3(dot(row0, p), dot(row1, p), dot(row2, p));
    w_normal = vec3(dot(row0.xyz, normal), dot(row1.xyz, normal), dot(row2.xyz, normal));
    cut_normal = vec3(dot(row0.xyz, cut.xyz), dot(row1.xyz, cut.xyz), dot(row2.xyz, cut.xyz));
    wedge_x = vec3(row0.x, row1.x, row2.x);
    wedge_y = vec3(row0.y, row1.y, row2.y);
    own = at;
    own_normal = normal;
    v_what = what;
    v_cut = cut;
    gl_Position = view * vec4(w_at, 1.0);
}
