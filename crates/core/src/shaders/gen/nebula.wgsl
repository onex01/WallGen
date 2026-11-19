// Космос: туманность, дым, пыль, буря.
// Варианты: cosmic, smoke, dust, storm.

fn nebula_density(p: vec2<f32>, sd: f32, t: f32) -> f32 {
    let oct = clamp(P.detail, 3.0, 7.0);
    var q = p;

    let w = vec2<f32>(
        fbm(q * 1.1 + vec2<f32>(sd + t * 0.15, 2.1), oct),
        fbm(q * 1.1 + vec2<f32>(5.9, sd + 4.3 - t * 0.10), oct),
    ) - vec2<f32>(0.5);
    q = q + w * (1.3 + 1.4 * P.warp);

    var n = fbm_energy(q * (1.2 + 0.4 * P.scale), oct);
    // уплотнения
    n = pow(clamp(n * 1.35 - 0.12, 0.0, 1.0), 1.7);
    return n;
}

@fragment
fn fs_nebula(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.15);

    var n: f32;
    var col: vec3<f32>;

    if (v == 1) {
        // smoke: серый дым, холодные оттенки
        let d = nebula_density(p * 1.3, sd, t);
        n = d;
        col = mix(palette_c(0.05), palette_c(0.75), smoothstep(0.15, 0.85, d));
        col = col * (0.55 + 0.6 * d);
    } else if (v == 2) {
        // dust: звёздная пыль, много мелочи
        let d = nebula_density(p * 1.6, sd, t);
        n = d;
        col = palette_c(0.08) + palette_c(0.7) * pow(d, 3.0) * 0.8;
        let points = smoothstep(0.9955, 1.0, hash21(floor(p * 260.0) + sd));
        col = col + palette_raw(0.98) * points * (0.6 + beat_flash() * 1.4);
    } else if (v == 3) {
        // storm: плотные вихревые облака
        var q = p;
        let ang = atan2(q.y, q.x);
        let rad = length(q);
        q = rot2(q, rad * 0.7 - t * 0.06);
        let d = nebula_density(q * 1.1, sd, t);
        n = d;
        col = mix(palette_c(0.10), palette_c(0.9), smoothstep(0.2, 0.9, d));
        col = col * (0.6 + 0.7 * d);
        col = col + palette_c(0.95) * pow(d, 5.0) * 0.6;
    } else {
        // cosmic: цветная туманность с ядрами
        let d = nebula_density(p, sd, t);
        n = d;
        let hue = fbm(p * 0.7 + vec2<f32>(sd, t * 0.08), 2.0);
        col = palette_c(clamp(hue * 0.6 + d * 0.5, 0.0, 1.0));
        col = col * (0.25 + 1.1 * d);
        // яркие ядра
        col = col + palette_c(0.95) * pow(smoothstep(0.55, 0.95, d), 2.0) * 1.3;
        // звёзды
        let stars = smoothstep(0.9965, 1.0, hash21(floor(p * 300.0) + sd));
        col = col + palette_raw(0.99) * stars * (0.8 + beat_flash() * 1.2);
    }

    // бит: вспышка по ярким участкам
    col = col + palette_raw(0.98) * beat_flash() * 0.35 * smoothstep(0.4, 0.9, n);

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}

