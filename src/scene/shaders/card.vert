uniform mat4 model, view;
out vec2 uv;
void main() {
    vec2 q = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    uv = vec2(q.x, 1. - q.y);
    gl_Position = view * model * vec4(q - .5, 0, 1);
    gl_Position.y *= -1.; // the picture is upside down, see blit.frag
}
