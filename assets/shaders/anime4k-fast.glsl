//!HOOK MAIN
//!BIND HOOKED
//!DESC Velvet Anime4K Fast (Restore)

// MIT License - Copyright (c) 2026 Velvet Contributors
// Lightweight 5-tap edge-aware luma restoration pass for animated content.
// Operates strictly on BT.709 luma so Cb/Cr chroma invariants are preserved.

#define STRENGTH 0.48
#define LINE_DARKEN 0.14
#define EDGE_THRESHOLD 0.025

float get_luma(vec3 rgb) {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

vec4 hook() {
    vec4 center = HOOKED_tex(HOOKED_pos);
    float yc = get_luma(center.rgb);

    float yn = get_luma(HOOKED_texOff(vec2( 0.0, -1.0)).rgb);
    float ys = get_luma(HOOKED_texOff(vec2( 0.0,  1.0)).rgb);
    float yw = get_luma(HOOKED_texOff(vec2(-1.0,  0.0)).rgb);
    float ye = get_luma(HOOKED_texOff(vec2( 1.0,  0.0)).rgb);

    float y_avg = 0.25 * (yn + ys + yw + ye);
    float y_min = min(yc, min(min(yn, ys), min(yw, ye)));
    float y_max = max(yc, max(max(yn, ys), max(yw, ye)));

    // Edge-aware weight suppresses flat-area noise amplification.
    float grad = abs(yn - ys) + abs(yw - ye);
    float edge_w = smoothstep(EDGE_THRESHOLD, EDGE_THRESHOLD * 4.0, grad);

    // High-pass restoration + subtle dark-line crispness.
    float detail = yc - y_avg;
    float line_push = min(detail, 0.0) * LINE_DARKEN * edge_w;
    float y_restored = yc + detail * STRENGTH * edge_w + line_push;

    // Anti-ringing clamp to local neighborhood envelope.
    y_restored = clamp(y_restored, y_min, y_max);

    float delta_y = y_restored - yc;
    vec3 out_rgb = clamp(center.rgb + vec3(delta_y), 0.0, 1.0);
    return vec4(out_rgb, center.a);
}
