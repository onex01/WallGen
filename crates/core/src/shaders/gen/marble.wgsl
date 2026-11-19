// Мрамор / чернила в воде / нефть / туманность.
// Варианты: ink, marble, oil, nebula.

fn marble_warp(p: vec2<f32>, sd: f32) -> vec2<f32> {
    let oct = clamp(P.detail, 2.0, 7.0);
    let t = P.time * 0.10;

    let w1 = vec2<f32>(
        fbm(p * 0.9 + vec2<f32>(sd + t, 1.7), oct),
        fbm(p * 0.9 + vec2<f32>(4.3, sd + 6.1 - t * 0.7), oct),
    ) - vec2<f32>(0.5);
    let q1 = p + w1 * (1.1 + 1.5 * P.warp);

    let w2 = vec2<f32>(
        fbm(q1 * 2.0 + vec2<f32>(sd + 9.2, 2.8 + t * 0.6), oct - 1.0),
        fbm(q1 * 2.0 + vec2<f32>(7.7, sd + 13.4), oct - 1.0),
    ) - vec2<f32>(0.5);
    let q2 = q1 + w2 * (0.5 + 0.8 * P.warp);

    let w3 = vec2<f32>(
        fbm_energy(q2 * 4.3 + vec2<f32>(sd + 2.2, 5.9), max(oct - 2.0, 1.0)),
        fbm_energy(q2 * 4.3 + vec2<f32>(1.1, sd + 8.3), max(oct - 2.0, 1.0)),
    ) - vec2<f32>(0.5);
    return q2 + w3 * (0.2 + 0.35 * P.warp);
}

@fragment
fn fs_marble(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));

    var p = frame_coords(pc) * P.scale;

    let q = marble_warp(p, sd);

    let freq = 1.1 + 0.5 * P.scale;
    let base = fbm_energy(q * freq + vec2<f32>(sd, 0.0), clamp(P.detail, 2.0, 6.0));
    var t = clamp(base * 1.15 - 0.05, 0.0, 1.0);

    var col: vec3<f32>;

    if (v == 0) {
        // ink: высокий контраст, тёмная основа, цветные прожилки
        col = palette_c(t);
        let layer = fbm(q * 2.6 + sd * 1.7, 3.0);
        col = mix(col, palette_c(clamp(t + 0.35, 0.0, 1.0)), smoothstep(0.35, 0.75, layer) * 0.45);
        let fil = abs(fract(base * (5.0 + 3.0 * P.bands / 7.0)) - 0.5);
        let filament = exp(-fil * fil * 900.0);
        col = col + palette_raw(0.97) * filament * (0.06 + 0.30 * P.gloss) * smoothstep(0.15, 0.6, base);
        let depth = smoothstep(0.2, 0.9, base);
        col = col * (0.55 + 0.65 * depth) + palette_c(0.8) * pow(depth, 3.0) * 0.12 * P.gloss;

    } else if (v == 1) {
        // marble: светлый камень с цветными жилами
        let veins = 1.0 - abs(fbm(q * 2.2 + sd, 4.0) * 2.0 - 1.0);
        let vein_mask = pow(veins, 3.0);
        col = mix(palette_c(0.12), palette_c(0.85), smoothstep(0.25, 0.85, base));
        col = mix(col, palette_c(0.55), vein_mask * 0.7);
        col = col * (0.85 + 0.30 * smoothstep(0.0, 1.0, veins));

    } else if (v == 2) {
        // oil: переливающиеся плёнки, радужные полосы
        col = palette_c(t);
        let shift = sin(base * 18.0 + P.time * 0.6 + sd) * 0.5 + 0.5;
        col = mix(col, palette_c(clamp(t + 0.45 * shift, 0.0, 1.0)), 0.55);
        col = col * (0.8 + 0.4 * smoothstep(0.2, 0.8, base));
        col = col + palette_raw(0.9) * pow(shift, 6.0) * 0.25 * P.gloss;

    } else {
        // nebula: тёмный космос с яркими ядрами
        let core = smoothstep(0.55, 0.95, base);
        col = palette_c(0.06) + palette_c(t) * (0.35 + 0.75 * base);
        col = col + palette_c(0.9) * core * 1.6;
        let dust = smoothstep(0.35, 0.55, fbm(q * 3.4 + sd, 3.0));
        col = col * (1.0 - 0.55 * dust * (1.0 - core));
    }

    // бит: импульс яркости в ядрах
    col = col + palette_raw(0.98) * beat_flash() * 0.30 * smoothstep(0.45, 0.9, base);

    col = col * (0.95 + 0.10 * fbm(q * 6.0 + sd, 2.0));

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
