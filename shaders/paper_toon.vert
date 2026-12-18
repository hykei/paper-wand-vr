#version 450
#extension GL_EXT_multiview : enable

layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec3 in_normal;

layout(set = 0, binding = 0) uniform CameraUbo {
    mat4 view_proj[2];
    vec4 eye_pos[2];
    vec4 sun_dir; // xyz = normalized sun direction
} ubo;

layout(push_constant) uniform DrawPush {
    mat4 model;
    vec4 base_color;
    vec4 emissive_ink; // rgb = emissive, a = ink_thickness
    vec4 extra;        // x = paper_grain, y = hit_flash
} push;

layout(location = 0) out vec3 out_world_pos;
layout(location = 1) out vec3 out_world_normal;
layout(location = 2) out vec3 out_eye_pos;

void main() {
    vec4 world_pos = push.model * vec4(in_pos, 1.0);
    // Uniform / near-uniform transforms: upper 3x3 normal transform (invert-transpose via cofactor for non-uniform scale)
    mat3 normal_mat = transpose(inverse(mat3(push.model)));
    out_world_pos = world_pos.xyz;
    out_world_normal = normalize(normal_mat * in_normal);
    out_eye_pos = ubo.eye_pos[gl_ViewIndex].xyz;
    gl_Position = ubo.view_proj[gl_ViewIndex] * world_pos;
}
