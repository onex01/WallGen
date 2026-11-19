// Растровые точки и полутон.
// Варианты: dots, lines, cross, hex.


@fragment
fn fs_halftone(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale * 1.4;
    p = p / (1.0 + P.react_bass * P.bass * 0.10);

    // поле «интенсивности» — им модулируется размер точки
    var q = p + (vec2<f32>(fbm(p * 0.6 + sd, 3.0), fbm(p * 0.6 + sd + 6.0, 3.0)) - 0.5) * 1.4 * P.warp;
    let field = fbm_energy(q * (1.0 + 0.5 * P.scale) + vec2<f32>(sd, t * 0.06), clamp(P.detail, 2.0, 6.0));
    let energy = clamp(field * 1.1 + beat_flash() * 0.4, 0.0, 1.0);

    let cell = 6.28 / clamp(P.bands, 4.0, 40.0);

    var dist = 0.0;
    var local = vec2<f32>(0.0);
    var shape = 0.0;

    if (v == 1) {
        // lines: растровые линии
        var r = p;
        r = vec2<f32>(r.x * 0.866 - r.y * 0.5, r.x * 0.5 + r.y * 0.866);
        let g = fract(r / cell) - 0.5;
        local = g;
        dist = abs(g.y);
        let w = mix(0.02, 0.5, energy);
        let sh = 1.0 - smoothstep(w - 0.02, w, dist);
        let col_t = clamp(0.3 + 0.5 * field, 0.0, 1.0);
        let col = palette_c(col_t) * sh;
        let bg = palette_c(0.06);
        return vec4<f32>(max(mix(bg, col, sh), vec3<f32>(0.0)), 1.0);

    } else if (v == 2) {
        // cross: точки-крестики
        let g = fract(p / cell) - 0.5;
        local = g;
        dist = min(abs(g.x), abs(g.y));
        let size = mix(0.10, 0.55, energy);
        let arm = 1.0 - smoothstep(size * 0.4, size * 0.5, abs(max(abs(g.x), abs(g.y)) - size * 0.5));
        let thick = 1.0 - smoothstep(0.02, 0.06, dist);
        shape = arm * thick;

    } else if (v == 3) {
        // hex: гексагональные точки
        let g = hex_coords(p);
        local = g;
        dist = length(g);
        let size = mix(0.10, 0.48, energy) * cell;
        shape = 1.0 - smoothstep(size * 0.85, size, dist);

    } else {
        // dots: классический полутон
        let g = fract(p / cell) - 0.5;
        local = g;
        dist = length(g);
        // угол поворота растра по полю
        var rp = local;
        let a = field * 3.14159 * 0.5 + sd;
        rp = vec2<f32>(rp.x * cos(a) - rp.y * sin(a), rp.x * sin(a) + rp.y * cos(a));
        dist = length(rp);
        let size = mix(0.06, 0.5, energy);
        shape = 1.0 - smoothstep(size * 0.8, size, dist);
    }

    // сборка: точки цветные, фон тёмный
    let col_t = clamp(0.25 + 0.65 * field, 0.0, 1.0);
    let dot_col = palette_c(col_t);
    let bg = palette_c(0.04) * (0.85 + 0.3 * fbm(p * 2.0 + sd, 2.0));
    var out = mix(bg, dot_col * (0.55 + 0.7 * energy), shape);

    // блеск центра точки
    out = out + palette_raw(0.95) * pow(shape, 3.0) * 0.25;

    return vec4<f32>(max(out, vec3<f32>(0.0)), 1.0);
}
