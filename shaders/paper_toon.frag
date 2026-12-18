#version 450

layout(location = 0) in vec3 in_world_pos;
layout(location = 1) in vec3 in_world_normal;
layout(location = 2) in vec3 in_eye_pos;

layout(set = 0, binding = 0) uniform CameraUbo {
    mat4 view_proj[2];
    vec4 eye_pos[2];
    vec4 sun_dir;
} ubo;

layout(push_constant) uniform DrawPush {
    mat4 model;
    vec4 base_color;
    vec4 emissive_ink; // rgb = emissive, a = ink_thickness
    vec4 extra;        // x = paper_grain, y = hit_flash
} push;

layout(location = 0) out vec4 out_color;

// Ultra-fast single-tap Japanese washi paper fiber grain (Adreno 740 mobile-friendly ALU)
float fast_washi_grain(vec3 wp) {
    vec2 p = floor((wp.xz + wp.yy * 0.7) * 24.0);
    float h = fract(dot(p, vec2(12.9898, 78.233)) * 0.0137);
    float fiber = fract(dot(floor(wp.xy * vec2(38.0, 9.0)), vec2(37.7, 17.3)) * 0.0191);
    return (h * 0.6 + fiber * 0.4) - 0.5;
}

void main() {
    vec3 n = normalize(in_world_normal);
    vec3 v = normalize(in_eye_pos - in_world_pos);
    vec3 l = normalize(ubo.sun_dir.xyz);

    float ndotl = dot(n, l);
    float ndotv = clamp(dot(n, v), 0.0, 1.0);

    vec3 base = push.base_color.rgb;
    // Classic Japanese anime shadow tint shifts slightly toward cool indigo-violet
    vec3 shadow = vec3(base.r * 0.56, base.g * 0.54, min(base.b * 0.68 + 0.04, 1.0));
    vec3 ink = vec3(0.11, 0.09, 0.14);

    // 1. Crisp 3-step Japanese anime cel shading
    float lit_band = smoothstep(0.16, 0.24, ndotl);
    float hi_band = smoothstep(0.68, 0.75, ndotl);

    vec3 color = mix(shadow, base, lit_band);
    color = mix(color, min(base * 1.18 + vec3(0.05, 0.04, 0.02), vec3(1.0)), hi_band * 0.6);

    // 2. Washi paper craft fiber texture
    float grain = fast_washi_grain(in_world_pos);
    color += vec3(grain * push.extra.x * 0.14);

    // 3. Hand-inked Japanese cartoon contour outline (Fresnel ink rim)
    float ink_t = push.emissive_ink.a;
    if (ink_t > 0.01) {
        float rim = 1.0 - ndotv;
        float ink_mask = smoothstep(0.94 - ink_t, 1.04 - ink_t, rim);
        color = mix(color, ink, ink_mask * 0.88);
    }

    // 4. Magical emissive glow + white anime hit-flash
    color += push.emissive_ink.rgb;
    color = mix(color, vec3(1.0, 0.97, 0.90), clamp(push.extra.y, 0.0, 1.0));

    out_color = vec4(color, push.base_color.a);
}
