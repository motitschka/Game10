layout(location = 0) in vec3 corner;
layout(location = 1) in vec3 colour;
layout(location = 2) in float material;
uniform mat4 model, view;
out vec3 at, col;
flat out int mat;
void main() {
    vec4 w = model * vec4(corner, 1);
    at = w.xyz;
    col = colour;
    mat = int(material + .5);
    gl_Position = view * w;
}
