// Жидкость: капли, желе, метаболы, расплавленный металл.
// Варианты: blobs, gel, drops, metal.

/// Поле расстояний до ближайшей из точек (метаболы).
fn metaballs(p: vec2<f32>, sd: f32, t: f32, count: i32) -> f32 {
    var sum = 0.0;
    for (var i = 0; i < 12; i = i + 1) {
        if (i >= count) { break; }
        let fi = f32(i);
        var c = (hash22(vec2<f32>(fi * 5.3 + 1.0, sd)) - 0.5) * vec2<f32>(3.0, 2.0);
        c.x = c.x + sin(t * (0.4 + 0.3 * hash11(fi)) + fi) * 0.5;
        c.y = c.y + cos(t * (0.35 + 0.25 * hash11(fi * 2.7)) + fi * 1.7) * 0.4;

        let r = 0.35 + 0.25 * hash11(fi * 7.1 + sd);
        let d = length(p - c);
        sum = sum + (r * r) / (d * d + 0.02);
    }
    return sum;
}

@fragment
fn fs_liquid(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.12);

    var col: vec3<f32>;

    if (v == 2) {
        // drops: отдельные капли с бликом
        let n = i32(clamp(P.bands, 2.0, 10.0));
        var best = 1e9;
        var best_i = 0.0;
        for (var i = 0; i < 10; i = i + 1) {
            if (i >= n) { break; }
            let fi = f32(i);
            var c = (hash22(vec2<f32>(fi * 4.1, sd)) - 0.5) * vec2<f32>(2.6, 1.8);
            c = c + vec2<f32>(sin(t * 0.3 + fi), cos(t * 0.27 + fi * 2.0)) * 0.25;
            let r = 0.16 + 0.16 * hash11(fi * 9.3 + sd);
            let d = length(p - c) - r;
            if (d < best) {
                best = d;
                best_i = fi;
            }
        }
        let inside = smoothstep(0.01, -0.01, best);
        let centre = (hash22(vec2<f32>(best_i * 4.1, sd)) - 0.5) * vec2<f32>(2.6, 1.8)
                   + vec2<f32>(sin(t * 0.3 + best_i), cos(t * 0.27 + best_i * 2.0)) * 0.25;
        let rr = 0.16 + 0.16 * hash11(best_i * 9.3 + sd);
        let off = (p - centre) / rr;
        let nrm = normalize(vec3<f32>(off, sqrt(max(1.0 - dot(off, off), 0.02))));
        let spec = pow(max(dot(nrm, normalize(vec3<f32>(-0.5, -0.6, 0.7))), 0.0), 28.0);
        let base = palette_c(0.5 + 0.5 * hash11(best_i * 3.3 + sd));
        col = palette_c(0.05) + base * inside * (0.5 + 0.7 * spec) + palette_raw(0.99) * inside * spec * 1.4;

    } else if (v == 3) {
        // metal: расплавленный металл, полосы хрома
        let f = metaballs(p, sd, t * 0.6, i32(clamp(P.bands, 3.0, 12.0)));
        let e = 2.0 / res.y;
        let f2 = metaballs(p + vec2<f32>(e, 0.0), sd, t * 0.6, i32(clamp(P.bands, 3.0, 12.0)));
        let slope = (f2 - f) / e;
        let band = fract(f * 0.8 + slope * 0.05);
        let h = sin(band * 3.14159 * 2.0) * 0.5 + 0.5;
        col = mix(palette_c(0.15), palette_c(0.95), h);
        col = col * (0.6 + 0.8 * smoothstep(0.3, 0.9, f));

    } else {
        // blobs / gel: метаболы со стеклянной поверхностью
        let n = i32(clamp(P.bands, 3.0, 12.0));
        let f = metaballs(p, sd, t, n);
        let eps = 2.0 / res.y;
        let fx = metaballs(p + vec2<f32>(eps, 0.0), sd, t, n);
        let fy = metaballs(p + vec2<f32>(0.0, eps), sd, t, n);
        let nrm = normalize(vec3<f32>(-(fx - f) / eps * 0.02, -(fy - f) / eps * 0.02, 1.0));

        var threshold = 1.2;
        if (v == 1) { threshold = 1.6; }
        let surface = smoothstep(threshold - 0.25, threshold + 0.25, f);
        let light = normalize(vec3<f32>(-0.4, -0.5, 0.75));
        let spec = pow(max(dot(nrm, normalize(light + vec3<f32>(0.0, 0.0, 1.0))), 0.0), 40.0);
        let diff = max(dot(nrm, light), 0.0);

        let base = palette_c(clamp(0.35 + 0.45 * (1.0 - surface) + 0.2 * diff, 0.0, 1.0));
        col = palette_c(0.04) * (1.0 - surface) + base * surface * (0.7 + 0.5 * diff);
        col = col + palette_raw(0.99) * spec * surface * (0.4 + 1.2 * P.gloss);
        // внутреннее свечение
        col = col + palette_c(0.8) * pow(1.0 - surface, 2.0) * smoothstep(0.2, 1.2, f) * 0.35;
    }

    col = col + palette_raw(0.97) * beat_flash() * 0.25;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
