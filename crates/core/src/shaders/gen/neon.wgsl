// Неоновые линии на чёрном.
// Варианты: contour (изополосы), tubes (трубки), grid (сетка), pulse (бегущие импульсы).

fn neon_field(p: vec2<f32>, sd: f32) -> f32 {
    let oct = clamp(P.detail * 0.45, 1.0, 3.0);
    let t = P.time * 0.10;

    let w1 = vec2<f32>(
        fbm(p * 0.8 + vec2<f32>(sd + t, 3.1), oct),
        fbm(p * 0.8 + vec2<f32>(5.3, sd + 7.9 - t * 0.6), oct),
    ) - vec2<f32>(0.5);
    let w2 = vec2<f32>(
        fbm(p * 2.1 + vec2<f32>(sd + 11.0, 1.4), max(oct - 1.0, 1.0)),
        fbm(p * 2.1 + vec2<f32>(3.7, sd + 15.2), max(oct - 1.0, 1.0)),
    ) - vec2<f32>(0.5);

    let q = p + (w1 * 2.6 + w2 * 0.5) * (0.5 + P.warp);

    let dir = normalize(vec2<f32>(0.55, 0.83));
    return dot(q, dir) * (0.35 + 0.35 * P.scale);
}

@fragment
fn fs_neon(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));

    let p = frame_coords(pc);

    var col = palette_raw(0.01) * 0.9;
    var core = 0.0;
    var halo = 0.0;
    var tint = palette_c(0.7);

    if (v == 0) {
        // contour: изополосы искривлённого поля
        let f = neon_field(p, sd);
        let bands = clamp(P.bands, 3.0, 24.0) * (1.0 + P.react_bass * P.bass * 0.3);
        let u = fract(f * bands);
        let d = abs(u - 0.5) * 2.0;
        core = 1.0 - smoothstep(0.0, 0.16, d);
        halo = exp(-d * d * 9.0);
        let wide = exp(-d * d * 2.2);
        tint = palette_c(0.5 + 0.5 * sin(f * 1.9 + sd * 2.0));
        col = col + tint * (wide * 0.16 + halo * 0.5);
        col = col + palette_raw(0.99) * core * (0.75 + 0.6 * P.gloss);
        let gaps = smoothstep(0.18, 0.42, fbm(p * 3.0 + sd * 2.0, 3.0));
        col = col * (0.35 + 0.65 * gaps);

    } else if (v == 1) {
        // tubes: толстые трубки с сильным свечением
        let f = neon_field(p * 0.8, sd);
        let bands = clamp(P.bands * 0.5, 2.0, 10.0);
        let u = fract(f * bands);
        let d = abs(u - 0.5) * 2.0;
        let r = 0.10 + 0.06 * P.gloss + 0.05 * P.react_bass * P.bass;
        core = 1.0 - smoothstep(r * 0.6, r, d);
        halo = exp(-d * d * 5.0);
        tint = palette_c(fract(f * 0.22 + sd * 0.1));
        col = col + tint * halo * 0.55;
        col = col + palette_raw(0.99) * core * 0.9;

    } else if (v == 2) {
        // grid: неоновая сетка с перспективой
        var q = p;
        let horizon = 0.15;
        if (q.y < horizon) {
            let depth = (horizon - q.y) * 2.4 + 0.12;
            q.x = q.x / depth;
        }
        let period = 0.22;
        let dx = abs(fract(q.x / period) - 0.5) * period;
        let dy = abs(fract(q.y / (period * 1.4)) - 0.5) * period;
        let dl = min(dx, dy);
        core = exp(-dl * dl * 9000.0);
        halo = exp(-dl * dl * 700.0) * 0.22;
        tint = palette_c(0.5 + 0.5 * sin(q.y * 0.8 + P.time * 0.3 + sd));
        col = col + tint * halo;
        col = col + palette_raw(0.99) * core * 0.9;

    } else {
        // pulse: концентрические волны от центров
        let n = i32(clamp(P.bands, 2.0, 8.0));
        var acc = 0.0;
        for (var i = 0; i < 8; i = i + 1) {
            if (i >= n) { break; }
            let fi = f32(i);
            var c = (hash22(vec2<f32>(fi * 3.7, sd)) - 0.5) * vec2<f32>(3.0, 2.0);
            let phase = fract(P.time * (0.25 + 0.15 * hash11(fi)) + hash11(fi * 2.3));
            let r = length(p - c);
            let ring_d = abs(r - phase * 2.6) * 6.0;
            acc = acc + exp(-ring_d * ring_d) * (1.0 - phase);
        }
        core = acc;
        tint = palette_c(0.5 + 0.5 * sin(P.time * 0.2 + sd));
        col = col + tint * acc * 0.5;
        col = col + palette_raw(0.99) * acc * 0.6;
    }

    // бит: общая вспышка + усиление свечения
    col = col + palette_raw(0.95) * beat_flash() * 0.28;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
