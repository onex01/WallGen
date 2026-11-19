// Волокна, струи, энергия.
// Варианты: fibers, veins, energy, silk.

/// Поле потока для линий тока (curl-like из fbm).
fn strand_flow(p: vec2<f32>, sd: f32, t: f32) -> vec2<f32> {
    let eps = 0.05;
    let n1 = fbm(p * 0.9 + vec2<f32>(sd, t * 0.10), 4.0);
    let n2 = fbm(p * 0.9 + vec2<f32>(eps, 0.0) + vec2<f32>(sd, t * 0.10), 4.0);
    let n3 = fbm(p * 0.9 + vec2<f32>(0.0, eps) + vec2<f32>(sd, t * 0.10), 4.0);
    let g = vec2<f32>(n2 - n1, n3 - n1) / eps;
    // перпендикуляр к градиенту — линии тока
    return normalize(vec2<f32>(-g.y, g.x) + vec2<f32>(1e-5)) * (0.6 + 0.5 * P.warp);
}

@fragment
fn fs_strands(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.10);

    var col = palette_c(0.03) * 0.7;

    if (v == 1) {
        // veins: вены — извилистые, ветвящиеся
        let q = p + (vec2<f32>(fbm(p * 1.2 + sd, 3.0), fbm(p * 1.2 + sd + 7.0, 3.0)) - 0.5) * 1.4 * P.warp;
        let n = abs(fbm(q * 2.4 + vec2<f32>(sd, t * 0.05), 4.0) * 2.0 - 1.0);
        let vein = pow(1.0 - n, 8.0);
        let glow = pow(1.0 - n, 3.0) * 0.25;
        col = palette_c(0.35 + 0.4 * n) * (vein * 1.1 + glow);
        col = col + palette_raw(0.9) * vein * 0.4;

    } else if (v == 2) {
        // energy: лучи энергии с вспышками
        let n = i32(clamp(P.bands, 3.0, 18.0));
        for (var i = 0; i < 18; i = i + 1) {
            if (i >= n) { break; }
            let fi = f32(i);
            var q = p;
            let ang = hash11(fi * 3.7 + sd) * 6.2831;
            q = vec2<f32>(q.x * cos(ang) - q.y * sin(ang), q.x * sin(ang) + q.y * cos(ang));
            let wob = (fbm(vec2<f32>(q.y * 2.0, fi) + vec2<f32>(t * 0.3, sd), 3.0) - 0.5) * 0.7 * P.warp;
            let d = abs(q.x - (hash11(fi * 5.1) - 0.5) * 1.4 + wob);
            let pulse = pow(max(sin(t * 1.3 + fi * 1.7), 0.0), 6.0);
            let line = exp(-d * d * 2600.0);
            let hale = exp(-d * d * 120.0) * 0.25;
            col = col + palette_c(0.5 + 0.5 * sin(fi + t * 0.4)) * (line + hale) * (0.5 + 0.9 * pulse);
        }

    } else {
        // fibers / silk: тонкие волокна вдоль поля потока
        let strand_count = clamp(P.bands, 4.0, 24.0) * (1.0 + P.react_bass * P.bass * 0.2);
        var density = 0.16;
        if (v == 3) { density = 0.10; }

        var acc = 0.0;
        var hue = 0.0;
        let samples = 3;
        for (var s = 0; s < 3; s = s + 1) {
            let off = vec2<f32>(f32(s) * 0.37, f32(s) * 0.71);
            var q = p + off;
            // продвигаемся вдоль поля, накапливая «сдвиг фазы»
            var phase = 0.0;
            for (var step = 0; step < 6; step = step + 1) {
                let dir = strand_flow(q + vec2<f32>(t * 0.05), sd, t);
                q = q + dir * 0.12;
                phase = phase + length(dir) * 0.12;
            }
            // линии = изоповерхности фазы
            let f = dot(q, vec2<f32>(0.7, 0.7)) * strand_count * density;
            let line = abs(fract(f) - 0.5);
            acc = acc + exp(-line * line * 3400.0);
            hue = hue + fract(f * 0.15 + 0.5);
        }
        acc = acc / f32(samples);
        hue = hue / f32(samples);

        let base = palette_c(0.18 + 0.55 * hue);
        col = col + base * acc * 1.4;
        col = col + palette_raw(0.95) * pow(acc, 3.0) * 0.5;

        // мягкая подложка вдоль волокон
        let halo = fbm(p * 1.4 + vec2<f32>(t * 0.08, sd), 3.0);
        col = col + palette_c(0.45) * halo * 0.10;
    }

    col = col + palette_raw(0.97) * beat_flash() * 0.30;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}

