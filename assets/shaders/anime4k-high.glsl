//!HOOK MAIN
//!BIND HOOKED
//!DESC Velvet Anime4K High (Restore + Sharpen)

// MIT License - Copyright (c) 2026 Velvet Contributors
// Multi-tap edge-directed sharpening, subtle line thinning, and anti-ringing
// dehalo restoration pass for animated content. Preserves BT.709/sRGB chroma.

#define SHARPEN_STRENGTH 0.62
#define THIN_STRENGTH 0.20
#define DEHALO_LIMIT 0.85
#define NOISE_FLOOR 0.018

float get_luma(vec3 rgb) {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

vec4 hook() {
    vec4 center = HOOKED_tex(HOOKED_pos);
    float yc  = get_luma(center.rgb);

    float yn  = get_luma(HOOKED_texOff(vec2( 0.0, -1.0)).rgb);
    float ys  = get_luma(HOOKED_texOff(vec2( 0.0,  1.0)).rgb);
    float yw  = get_luma(HOOKED_texOff(vec2(-1.0,  0.0)).rgb);
    float ye  = get_luma(HOOKED_texOff(vec2( 1.0,  0.0)).rgb);

    float ynw = get_luma(HOOKED_texOff(vec2(-1.0, -1.0)).rgb);
    float yne = get_luma(HOOKED_texOff(vec2( 1.0, -1.0)).rgb);
    float ysw = get_luma(HOOKED_texOff(vec2(-1.0,  1.0)).rgb);
    float yse = get_luma(HOOKED_texOff(vec2( 1.0,  1.0)).rgb);

    // Sobel gradients for edge orientation and magnitude.
    float gx = (yne + 2.0 * ye + yse) - (ynw + 2.0 * yw + ysw);
    float gy = (ysw + 2.0 * ys + yse) - (ynw + 2.0 * yn + yne);
    float g_mag = length(vec2(gx, gy));
    float edge_mask = smoothstep(NOISE_FLOOR, NOISE_FLOOR * 5.0, g_mag);

    // Directional average perpendicular to the edge normal vs. isotropic blur.
    vec2 dir = (g_mag > 1e-4) ? (vec2(gx, gy) / g_mag) : vec2(1.0, 0.0);
    float wx = abs(dir.x);
    float wy = abs(dir.y);
    float y_across = (wx * 0.5 * (yw + ye) + wy * 0.5 * (yn + ys)) / max(wx + wy, 1e-4);
    float y_blur = (2.0 * (yn + ys + yw + ye) + (ynw + yne + ysw + yse)) / 12.0;

    // Edge-directed detail boost.
    float detail = (yc - y_blur) * 0.55 + (yc - y_across) * 0.45;
    float y_sharp = yc + detail * SHARPEN_STRENGTH * edge_mask;

    // Subtle dark-line thinning: pull bright side of dark lines slightly brighter
    // and tighten dark core without crushing flat shadows.
    float y_min_cross = min(yc, min(min(yn, ys), min(yw, ye)));
    float y_max_cross = max(yc, max(max(yn, ys), max(yw, ye)));
    float y_min = min(y_min_cross, min(min(ynw, yne), min(ysw, yse)));
    float y_max = max(y_max_cross, max(max(ynw, yne), max(ysw, yse)));

    float dark_core = clamp((y_blur - yc) * 2.5, 0.0, 1.0);
    float thin_delta = (y_max_cross - yc) * dark_core * THIN_STRENGTH * edge_mask;
    float y_combined = y_sharp - thin_delta * 0.35;

    // Dehalo soft clamp within the 3x3 luma envelope.
    float lo = mix(y_min, y_min_cross, DEHALO_LIMIT);
    float hi = mix(y_max, y_max_cross, DEHALO_LIMIT);
    float y_out = clamp(y_combined, lo, hi);

    float delta_y = y_out - yc;
    vec3 out_rgb = clamp(center.rgb + vec3(delta_y), 0.0, 1.0);
    return vec4(out_rgb, center.a);
}
