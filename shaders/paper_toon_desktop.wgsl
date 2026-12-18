struct CameraUbo {
    view_proj: mat4x4<f32>,
    eye_pos: vec4<f32>,
    sun_dir: vec4<f32>,
};

struct DrawUniform {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    emissive_ink: vec4<f32>,
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUbo;
@group(1) @binding(0) var<uniform> draw: DrawUniform;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let wp = draw.model * vec4<f32>(in.pos, 1.0);
    // Extract normal transform from model matrix columns (handles non-uniform scale cleanly)
    let c0 = draw.model[0].xyz;
    let c1 = draw.model[1].xyz;
    let c2 = draw.model[2].xyz;
    let inv_scale_n = vec3<f32>(
        in.normal.x / max(dot(c0, c0), 1e-6),
        in.normal.y / max(dot(c1, c1), 1e-6),
        in.normal.z / max(dot(c2, c2), 1e-6),
    );
    let wn = normalize(c0 * inv_scale_n.x + c1 * inv_scale_n.y + c2 * inv_scale_n.z);

    var out: VsOut;
    out.clip_pos = cam.view_proj * wp;
    out.world_pos = wp.xyz;
    out.world_normal = wn;
    return out;
}

fn fast_washi_grain(wp: vec3<f32>) -> f32 {
    let p = floor((wp.xz + wp.yy * 0.7) * 24.0);
    let h = fract(dot(p, vec2<f32>(12.9898, 78.233)) * 0.0137);
    let fiber = fract(dot(floor(wp.xy * vec2<f32>(38.0, 9.0)), vec2<f32>(37.7, 17.3)) * 0.0191);
    return (h * 0.6 + fiber * 0.4) - 0.5;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v = normalize(cam.eye_pos.xyz - in.world_pos);
    let l = normalize(cam.sun_dir.xyz);

    let ndotl = dot(n, l);
    let ndotv = clamp(dot(n, v), 0.0, 1.0);

    let base = draw.base_color.rgb;
    let shadow = vec3<f32>(base.r * 0.56, base.g * 0.54, min(base.b * 0.68 + 0.04, 1.0));
    let ink = vec3<f32>(0.11, 0.09, 0.14);

    let lit_band = smoothstep(0.16, 0.24, ndotl);
    let hi_band = smoothstep(0.68, 0.75, ndotl);

    var color = mix(shadow, base, lit_band);
    color = mix(color, min(base * 1.18 + vec3<f32>(0.05, 0.04, 0.02), vec3<f32>(1.0)), hi_band * 0.6);

    let grain = fast_washi_grain(in.world_pos);
    color += vec3<f32>(grain * draw.extra.x * 0.14);

    let ink_t = draw.emissive_ink.a;
    if ink_t > 0.01 {
        let rim = 1.0 - ndotv;
        let ink_mask = smoothstep(0.94 - ink_t, 1.04 - ink_t, rim);
        color = mix(color, ink, ink_mask * 0.88);
    }

    color += draw.emissive_ink.rgb;
    color = mix(color, vec3<f32>(1.0, 0.97, 0.90), clamp(draw.extra.y, 0.0, 1.0));

    return vec4<f32>(color, draw.base_color.a);
}
