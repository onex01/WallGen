// Топографические линии.
// Варианты: topo, terrain, lines, glow.

@fragment
fn fs_contour(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.10);

    // «рельеф»: fbm с domain warp
    var q = p + (vec2<f32>(fbm(p * 0.7 + sd, 3.0), fbm(p * 0.7 + sd + 9.3, 3.0)) - 0.5) * 1.2 * P.warp;
    q = q + vec2<f32>(t * 0.03, -t * 0.02);
    let h = fbm_energy(q * (1.1 + 0.4 * P.scale), clamp(P.detail, 2.0, 7.0));

    let levels = clamp(P.bands, 3.0, 30.0) * (1.0 + P.react_bass * P.bass * 0.25);
    let f = h * levels;
    let line_pos = abs(fract(f) - 0.5);

    var col: vec3<f32>;

    if (v == 1) {
        // terrain: заливка высот + контуры
        col = palette_c(h * 0.9 + 0.05) * (0.55 + 0.55 * h);
        let contour = exp(-line_pos * line_pos * 5000.0);
        col = col + palette_raw(0.92) * contour * 0.35;
        // тень от склона
        let e = 2.0 / res.y;
        let hx = fbm_energy((q + vec2<f32>(e, 0.0)) * 1.2, 4.0);
        let hy = fbm_energy((q + vec2<f32>(0.0, e)) * 1.2, 4.0);
        let shade = clamp(0.5 - (hx - h) / e * 0.02 - (hy - h) / e * 0.02, 0.0, 1.0);
        col = col * (0.6 + 0.7 * shade);

    } else if (v == 3) {
        // glow: только светящиеся линии на тёмном
        let core = exp(-line_pos * line_pos * 9000.0);
        let halo = exp(-line_pos * line_pos * 700.0) * 0.30;
        let hue = fract(h * 0.6 + t * 0.02);
        col = palette_c(0.05) * 0.8 + palette_c(hue) * (core + halo) * 1.3;
        col = col + palette_raw(0.98) * core * 0.5;

    } else if (v == 2) {
        // lines: чистые однотонные изолинии
        let line = smoothstep(0.44, 0.5, line_pos);
        col = mix(palette_c(0.12), palette_c(0.9), line);
        col = col * (0.7 + 0.5 * smoothstep(0.2, 0.9, h));
        // мажорные линии каждые 5 уровней
        let major = abs(fract(f / 5.0) - 0.5);
        col = col + palette_raw(0.99) * exp(-major * major * 9000.0) * 0.25;

    } else {
        // topo: бумажная карта
        let line = exp(-line_pos * line_pos * 4200.0);
        col = mix(palette_c(0.06), palette_c(0.75), line * 0.85);
        col = col * (0.65 + 0.6 * h);
        let major = abs(fract(f / 5.0) - 0.5);
        col = col + palette_raw(0.95) * exp(-major * major * 7000.0) * 0.3;
    }

    // бит: вспышка по «высоким» участкам
    col = col + palette_raw(0.97) * beat_flash() * 0.30 * smoothstep(0.4, 0.9, h);

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
