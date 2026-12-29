#version 450

layout(push_constant) uniform Push {
    vec2 viewport;
    vec2 atlas_inv;
} pc;

// Per-instance attributes (matches GpuInstance in src/gpu.rs)
layout(location = 0) in vec4 in_rect;    // x, y, w, h (physical px)
layout(location = 1) in vec4 in_uv;      // u0, v0, u1, v1 (atlas px)
layout(location = 2) in vec4 in_color;   // r, g, b, a (0..1, sRGB-encoded)
layout(location = 3) in vec4 in_params;  // radius, mode, softness, extra

layout(location = 0) out vec2 out_pos;
layout(location = 1) out vec2 out_uv;
layout(location = 2) out vec4 out_color;
layout(location = 3) out vec4 out_rect;
layout(location = 4) out vec4 out_params;

const vec2 CORNERS[4] = vec2[4](
    vec2(0.0, 0.0),
    vec2(1.0, 0.0),
    vec2(0.0, 1.0),
    vec2(1.0, 1.0)
);

void main() {
    vec2 c = CORNERS[gl_VertexIndex];
    // For shadow mode (mode == 2.0), expand quad by softness padding so shadow fades smoothly.
    float pad = (in_params.y > 1.5 && in_params.y < 2.5) ? in_params.z * 2.0 : 0.0;
    vec2 p = in_rect.xy - vec2(pad) + c * (in_rect.zw + vec2(pad * 2.0));
    vec2 ndc = (p / pc.viewport) * 2.0 - 1.0;
    gl_Position = vec4(ndc, 0.0, 1.0);

    out_pos = p;
    out_uv = mix(in_uv.xy, in_uv.zw, c) * pc.atlas_inv;
    out_color = in_color;
    out_rect = in_rect;
    out_params = in_params;
}
