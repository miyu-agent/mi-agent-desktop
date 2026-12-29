#version 450

layout(set = 0, binding = 0) uniform sampler2D u_atlas;

layout(location = 0) in vec2 in_pos;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec4 in_color;
layout(location = 3) in vec4 in_rect;
layout(location = 4) in vec4 in_params; // radius, mode, softness, extra

layout(location = 0) out vec4 out_color;

float sd_round_box(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
    float radius = in_params.x;
    float mode = in_params.y;
    float softness = in_params.z;

    if (mode > 0.5 && mode < 1.5) {
        // Mode 1: R8 glyph atlas
        float cov = texture(u_atlas, in_uv).r;
        float a = in_color.a * cov;
        if (a <= 0.002) discard;
        out_color = vec4(in_color.rgb, a);
        return;
    }

    vec2 half_size = in_rect.zw * 0.5;
    vec2 center = in_rect.xy + half_size;
    float r = clamp(radius, 0.0, min(half_size.x, half_size.y));
    float d = sd_round_box(in_pos - center, half_size, r);

    if (mode > 1.5 && mode < 2.5) {
        // Mode 2: soft drop shadow
        float blur = max(softness, 1.0);
        float a = (1.0 - smoothstep(-blur * 0.35, blur * 1.65, d)) * in_color.a;
        if (a <= 0.002) discard;
        out_color = vec4(in_color.rgb, a);
        return;
    }

    if (mode > 2.5 && mode < 3.5) {
        // Mode 3: rotated diamond gem (active indicator, liuyue motif)
        vec2 p = abs(in_pos - center) / max(half_size, vec2(1.0));
        float dm = (p.x + p.y - 1.0) * min(half_size.x, half_size.y) * 0.7071;
        float a = clamp(0.5 - dm, 0.0, 1.0) * in_color.a;
        if (a <= 0.002) discard;
        out_color = vec4(in_color.rgb, a);
        return;
    }

    if (mode > 3.5) {
        // Mode 4: crescent moon (liuyue motif)
        float rad = min(half_size.x, half_size.y);
        float d1 = length(in_pos - center) - rad;
        vec2 cut_center = center + vec2(rad * 0.42, -rad * 0.18);
        float d2 = length(in_pos - cut_center) - rad * 0.80;
        float d_moon = max(d1, -d2);
        float a = clamp(0.5 - d_moon, 0.0, 1.0) * in_color.a;
        if (a <= 0.002) discard;
        out_color = vec4(in_color.rgb, a);
        return;
    }

    // Mode 0: anti-aliased SDF rounded rect (with optional 1px border when softness > 0.5)
    float aa = max(fwidth(d), 0.7);
    if (softness > 0.5) {
        // Stroke ring
        float ring = 1.0 - smoothstep(0.0, aa, abs(d + softness * 0.5) - softness * 0.5);
        float a = ring * in_color.a;
        if (a <= 0.002) discard;
        out_color = vec4(in_color.rgb, a);
        return;
    }
    float cov = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
    float a = cov * in_color.a;
    if (a <= 0.002) discard;
    out_color = vec4(in_color.rgb, a);
}
