// Мягкий mesh / aurora градиент.
// Варианты: aurora (сияние), bloom (цветочные пятна), smoke (дым),
//           dawn (рассвет — горизонтальные полосы).

@fragment
fn fs_mesh(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));

    var p = frame_coords(pc);
    let t = P.time * 0.12;

    // бас «дышит» масштабом
    p = p / (P.scale * (1.0 + P.react_bass * P.bass * 0.22));

    let n = i32(clamp(P.bands, 2.0, 12.0));
    var acc = palette_c(0.03) * 0.45;
    var wsum = 0.45;

    for (var i = 0; i < 12; i = i + 1) {
        if (i >= n) { break; }
        let fi = f32(i);

        // позиции пятен медленно дрейфуют
        var c = hash22(vec2<f32>(fi * 3.17 + 1.0, sd));
        c = (c - vec2<f32>(0.5)) * vec2<f32>(2.4, 1.6);

        let drift = vec2<f32>(
            sin(t * (0.6 + hash11(fi * 3.1) * 0.8) + fi),
            cos(t * (0.5 + hash11(fi * 7.7) * 0.7) + fi * 2.1),
        );
        if (v == 3) {
            // dawn: пятна вытянуты в горизонтальные полосы
            c.y = (hash21(vec2<f32>(fi * 5.3, sd)) - 0.5) * 1.5;
            c.x = sin(t * 0.25 + fi) * 1.2;
        } else {
            c = c + drift * (0.25 + 0.2 * P.warp);
        }

        var r = 0.30 + 0.45 * hash21(vec2<f32>(fi * 7.3 + 2.0, sd + 5.0));
        r = r / max(P.scale, 0.1);
        r = r * (1.0 + P.react_bass * P.bass * 0.5);
        if (v == 2) { r = r * 1.5; }       // smoke — крупнее
        if (v == 1) { r = r * 0.75; }      // bloom — компактнее

        var wob: f32;
        if (v == 2) {
            // дым: сильное искажение, много октав
            wob = 0.55 * (fbm_energy(p * 2.2 + vec2<f32>(fi * 1.7, sd + t), 4.0) - 0.5) * P.warp;
        } else {
            wob = 0.22 * (fbm(p * 2.0 + vec2<f32>(fi * 1.7, sd), 3.0) - 0.5) * P.warp;
        }

        var d: f32;
        if (v == 3) {
            // dawn: расстояние по эллипсу, вытянутому по x
            d = length((p - c) * vec2<f32>(0.45, 1.6)) / r + wob;
        } else {
            d = length(p - c) / r + wob;
        }

        var w = exp(-d * d * 2.4);
        if (v == 1) { w = exp(-d * d * 4.5); }
        if (v == 2) { w = exp(-d * d * 1.4); }

        var tt = 0.22 + 0.72 * hash21(vec2<f32>(fi + 11.0, sd + 2.0));
        if (v == 1) { tt = 0.40 + 0.55 * hash21(vec2<f32>(fi + 3.0, sd)); }

        acc = acc + palette_c(tt) * w;
        wsum = wsum + w;
    }

    var col = acc / wsum;

    // реакция: бит добавляет вспышку, высокие — мелкую искру
    col = col + palette_c(0.85) * beat_flash() * 0.35;
    let sparkle = (fbm_energy(p * 6.0 + P.time * 0.4, 3.0) - 0.5) * P.react_treble * P.treble;
    col = col * (0.92 + 0.16 * fbm(p * 1.5 + sd, 3.0) + sparkle * 0.6);

    if (v == 2) {
        // дым: лёгкая дымка поверх
        let haze = fbm(p * 1.1 + vec2<f32>(sd, t * 0.5), 3.0);
        col = col * (0.85 + 0.3 * haze);
    }

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
