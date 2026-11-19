// Интерференция, круги на воде, плазма.
// Варианты: ripples, interference, plasma, sea.

@fragment
fn fs_waves(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.12);

    var col: vec3<f32>;

    if (v == 1) {
        // interference: сумма волн от нескольких источников
        let n = i32(clamp(P.bands, 2.0, 8.0));
        var sum = 0.0;
        for (var i = 0; i < 8; i = i + 1) {
            if (i >= n) { break; }
            let fi = f32(i);
            var c = (hash22(vec2<f32>(fi * 4.3 + 1.0, sd)) - 0.5) * vec2<f32>(2.6, 1.8);
            c = c + vec2<f32>(sin(t * 0.25 + fi), cos(t * 0.22 + fi * 1.5)) * 0.3;
            let r = length(p - c);
            sum = sum + sin(r * (8.0 + 4.0 * P.detail) - t * 2.2 * (1.0 + P.react_bass * P.bass)) / (1.0 + r * 1.5);
        }
        let h = sum / f32(n);
        col = palette_c(clamp(h * 0.5 + 0.5, 0.0, 1.0));
        col = col * (0.6 + 0.6 * smoothstep(-0.6, 0.6, h));
        col = col + palette_raw(0.95) * pow(abs(h), 8.0) * 0.5;

    } else if (v == 2) {
        // plasma: классическая плазма с движением
        let a = sin(p.x * 3.0 + t * 0.7);
        let b = sin(p.y * 3.0 + t * 0.5);
        let c = sin((p.x + p.y) * 2.5 + t * 0.6);
        let d = sin(length(p) * 4.0 - t * 0.9);
        var h = (a + b + c + d) * 0.25;
        h = h + (fbm_energy(p * 2.0 + sd, 3.0) - 0.5) * 0.5 * P.warp;
        col = palette_c(clamp(h * 0.5 + 0.5, 0.0, 1.0));
        col = col * (0.7 + 0.5 * smoothstep(-0.5, 0.5, h));

    } else if (v == 3) {
        // sea: волны в перспективе, как море
        var q = p;
        let horizon = 0.2;
        var depth = 1.0;
        if (q.y < horizon) {
            depth = (horizon - q.y) + 0.15;
            q.x = q.x / depth;
        }
        let h = sin(q.x * 2.0 + t * 1.1) * 0.5
              + sin(q.x * 3.7 - q.y * 5.0 + t * 1.7) * 0.3
              + (fbm_energy(vec2<f32>(q.x * 2.0, q.y * 3.0) + t * 0.3, 3.0) - 0.5) * 0.6;
        var shade = clamp(h * 0.5 + 0.5, 0.0, 1.0);
        // блики на гребнях
        let spec = pow(max(h, 0.0), 10.0);
        col = palette_c(0.15 + 0.6 * shade);
        col = col * (0.55 + 0.6 * shade);
        col = col + palette_raw(0.98) * spec * (0.3 + 0.8 * P.gloss);
        col = mix(palette_c(0.05), col, smoothstep(-1.0, 0.3, p.y));

    } else {
        // ripples: концентрические круги от случайных капель
        let n = i32(clamp(P.bands, 1.0, 6.0));
        var acc = 0.0;
        var hue = 0.0;
        for (var i = 0; i < 6; i = i + 1) {
            if (i >= n) { break; }
            let fi = f32(i);
            let c = (hash22(vec2<f32>(fi * 6.1, sd)) - 0.5) * vec2<f32>(2.8, 2.0);
            let period = 2.5 + 1.5 * hash11(fi * 2.2);
            let phase = fract(t / period + hash11(fi * 4.4));
            let radius = phase * 3.2;
            let d = abs(length(p - c) - radius);
            let ring = exp(-d * d * (500.0 + 800.0 * (1.0 - phase)));
            let falloff = (1.0 - phase);
            acc = acc + ring * falloff;
            hue = hue + ring * falloff * fract(fi * 0.37 + 0.2);
        }
        col = palette_c(0.08) + palette_c(clamp(hue * 0.6 + 0.4, 0.0, 1.0)) * acc * 1.5;
        col = col + palette_raw(0.95) * pow(acc, 3.0) * 0.6;
    }

    col = col + palette_raw(0.96) * beat_flash() * 0.28;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
