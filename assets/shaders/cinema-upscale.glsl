//!HOOK MAIN
//!BIND HOOKED
//!DESC Velvet Cinema Upscale (CAS Luma)

// MIT License - Copyright (c) 2026 Velvet Contributors
// Subtle AMD FidelityFX CAS-inspired luma-only contrast-adaptive sharpening
// tuned for live-action cinema. Preserves BT.709/sRGB color invariants.

#define SHARPNESS 0.45

float get_luma(vec3 rgb) {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

vec4 hook() {
    vec4 center = HOOKED_tex(HOOKED_pos);
    float e = get_luma(center.rgb);

    // 3x3 luma neighborhood:
    // a b c
    // d e f
    // g h i
    float a = get_luma(HOOKED_texOff(vec2(-1.0, -1.0)).rgb);
    float b = get_luma(HOOKED_texOff(vec2( 0.0, -1.0)).rgb);
    float c = get_luma(HOOKED_texOff(vec2( 1.0, -1.0)).rgb);
    float d = get_luma(HOOKED_texOff(vec2(-1.0,  0.0)).rgb);
    float f = get_luma(HOOKED_texOff(vec2( 1.0,  0.0)).rgb);
    float g = get_luma(HOOKED_texOff(vec2(-1.0,  1.0)).rgb);
    float h = get_luma(HOOKED_texOff(vec2( 0.0,  1.0)).rgb);
    float i = get_luma(HOOKED_texOff(vec2( 1.0,  1.0)).rgb);

    // Soft min and max (CAS cross + 3x3 blend) to suppress diagonal aliasing.
    float mn_cross = min(min(min(d, e), min(f, b)), h);
    float mn_full  = min(mn_cross, min(min(a, c), min(g, i)));
    float mn = 0.5 * (mn_cross + mn_full);

    float mx_cross = max(max(max(d, e), max(f, b)), h);
    float mx_full  = max(mx_cross, max(max(a, c), max(g, i)));
    float mx = 0.5 * (mx_cross + mx_full);

    // Contrast-adaptive amplification factor.
    float amp = clamp(min(mn, 1.0 - mx) / max(mx, 1e-5), 0.0, 1.0);
    amp = sqrt(amp);

    // CAS filter weight: peak ranges from -1/8 (soft) to -1/5 (strong).
    float peak = -1.0 / mix(8.0, 5.0, clamp(SHARPNESS, 0.0, 1.0));
    float w = amp * peak;

    float y_out = (e + w * (b + d + f + h)) / (1.0 + 4.0 * w);
    y_out = clamp(y_out, mn_full, mx_full);

    float delta_y = y_out - e;
    vec3 out_rgb = clamp(center.rgb + vec3(delta_y), 0.0, 1.0);
    return vec4(out_rgb, center.a);
}
