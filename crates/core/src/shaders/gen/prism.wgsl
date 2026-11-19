// Ирридесцентный голографик.
// Варианты: holo, spectrum, chrome, film.

/// Палитра-радуга для призмы: не «светится вся», а с тёмными провалами.
fn rainbow_film(t: f32) -> vec3<f32> {
    let a = t * 6.2831853;
    let base = vec3<f32>(
        0.5 + 0.5 * cos(a),
        0.5 + 0.5 * cos(a + 2.094),
        0.5 + 0.5 * cos(a + 4.188),
    );
    // пастельная радуга, уходящая в тёмный по краям
    return mix(vec3<f32>(0.03, 0.03, 0.05), base, 0.55);
}

@fragment
fn fs_prism(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.10);

    var col: vec3<f32>;

    if (v == 1) {
        // spectrum: чёткие радужные полосы
        var q = p + (vec2<f32>(fbm(p * 0.8 + sd, 3.0), fbm(p * 0.8 + sd + 5.0, 3.0)) - 0.5)
                   * 1.6 * P.warp;
        q = q + vec2<f32>(t * 0.06, 0.0);
        let f = dot(q, normalize(vec2<f32>(0.9, 0.44)));
        // резкие границы полос
        let band = fract(f * 1.7 + sd);
        let hue = band;
        col = rainbow_film(hue);
        // тёмные промежутки между полосами
        let gap = smoothstep(0.0, 0.10, band) * smoothstep(0.0, 0.10, 1.0 - band);
        col = col * (0.15 + 0.85 * gap);
        // мягкий светлый край полосы
        col = col + rainbow_film(band) * 0.5 * (1.0 - gap) * 0.6;

    } else if (v == 2) {
        // chrome: жидкий металл — тёмная основа, яркие отражения
        let q = p + (vec2<f32>(fbm(p * 1.1 + sd, 4.0), fbm(p * 1.1 + sd + 3.3, 4.0)) - 0.5)
                   * 1.3 * P.warp;
        let e = 0.012;
        let h = fbm(q * 1.4, 4.0);
        let hx = fbm((q + vec2<f32>(e, 0.0)) * 1.4, 4.0);
        let hy = fbm((q + vec2<f32>(0.0, e)) * 1.4, 4.0);
        // нормаль: наклон в единицах q, усиленный для металлического рельефа
        let slope = clamp(vec2<f32>((hx - h) / e, (hy - h) / e) * 0.55, vec2<f32>(-2.0), vec2<f32>(2.0));
        let nrm = normalize(vec3<f32>(-slope.x, -slope.y, 1.0));

        // окружение: тёмный низ, светлый верх, узкая яркая линия горизонта
        let up = clamp(nrm.y * 0.5 + 0.5, 0.0, 1.0);
        var env = vec3<f32>(0.02, 0.03, 0.05);
        env = env + vec3<f32>(0.16, 0.19, 0.26) * up * up;
        env = env + rainbow_film(0.60 + nrm.x * 0.35 + h * 0.12) * 0.22;
        let horizon = exp(-pow(nrm.y * 7.0, 2.0)) * 0.55;
        env = env + vec3<f32>(0.75, 0.78, 0.85) * horizon;

        let light = normalize(vec3<f32>(-0.4, -0.6, 0.7));
        let spec = pow(max(dot(nrm, light), 0.0), 120.0);
        col = env * (0.85 + 0.5 * max(dot(nrm, light), 0.0));
        col = col + vec3<f32>(1.0) * spec * (0.5 + 0.8 * P.gloss);

    } else if (v == 3) {
        // film: тонкая плёнка с радужными разводами
        let q = p + vec2<f32>(fbm(p * 0.6 + sd, 2.0) * 0.6, fbm(p * 0.6 + sd + 4.0, 2.0) * 0.6);
        let bands = fbm(q * 1.6 + vec2<f32>(sd, t * 0.05), 4.0);
        // ступенчатые зоны: цвет читается чисто
        let zone = floor(bands * 6.0) / 6.0;
        col = rainbow_film(zone + t * 0.01) * 1.4;
        col = mix(col, rainbow_film(zone + 0.15 + t * 0.01), smoothstep(0.2, 0.8, bands) * 0.6);
        col = col * (0.4 + 0.8 * smoothstep(0.05, 0.5, bands));
        let sheen = exp(-pow(q.x + q.y - sin(t * 0.4) * 1.2, 2.0) * 6.0);
        col = col + vec3<f32>(0.55, 0.50, 0.60) * sheen * 0.18;
        // мягкий градиент яркости по кадру
        col = col * (0.75 + 0.45 * smoothstep(-1.2, 1.2, q.y));

    } else {
        // holo: голографическая фольга — многоцветная, с блёстками
        let q = p + (vec2<f32>(fbm(p * 0.9 + sd, 3.0), fbm(p * 0.9 + sd + 2.2, 3.0)) - 0.5)
                   * 1.2 * P.warp;
        let f = fbm_energy(q * 1.8 + vec2<f32>(sd, t * 0.05), 4.0);
        // крупные зоны одного оттенка, чтобы читалось как фольга, а не грязь
        let zone = floor(f * 5.0 + q.x * 0.4 + q.y * 0.3) / 5.0;
        let hue = zone + t * 0.015;
        col = rainbow_film(hue) * 1.35;
        // внутри зоны — плавный сдвиг оттенка
        col = mix(col, rainbow_film(hue + 0.12), f * 0.55);
        // тёмные провалы
        col = col * (0.15 + 0.9 * smoothstep(0.15, 0.6, f));
        // мягкие блёстки фольги (не линии)
        let sparkle = pow(noise2(q * 60.0 + sd), 12.0);
        col = col + vec3<f32>(1.0) * sparkle * 0.30 * P.gloss;
        // бегущий блик
        let sweep = exp(-pow(q.x - sin(t * 0.3) * 1.5, 2.0) * 3.0);
        col = col + vec3<f32>(1.0) * sweep * 0.20 * P.gloss;
    }

    col = col + palette_raw(0.96) * beat_flash() * 0.18;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
