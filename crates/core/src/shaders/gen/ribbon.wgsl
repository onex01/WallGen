// Глянцевые ленты / стеклянные слои.
// Варианты: silk (плавный поток), glass (крупные стеклянные слои),
//           wave (горизонтальные волны), fold (складки с резкими гранями).

fn flow_field(p: vec2<f32>, sd: f32) -> f32 {
    let w1 = vec2<f32>(
        fbm(p * 0.55 + vec2<f32>(sd, 2.3), 2.0),
        fbm(p * 0.55 + vec2<f32>(6.1, sd + 8.7), 2.0),
    ) - vec2<f32>(0.5);
    let w2 = vec2<f32>(
        fbm(p * 1.4 + vec2<f32>(sd + 13.0, 4.4), 2.0),
        fbm(p * 1.4 + vec2<f32>(2.2, sd + 19.0), 2.0),
    ) - vec2<f32>(0.5);

    let q = p + (w1 * 2.4 + w2 * 0.35) * P.warp;
    let drift = P.time * 0.12;

    let dir = normalize(vec2<f32>(0.72, 0.69));
    let f = dot(q + vec2<f32>(drift, drift * 0.6), dir);

    let mod1 = (fbm_energy(q * 0.85 + vec2<f32>(sd * 1.3 + drift * 0.3, 3.7), 3.0) - 0.5) * 0.55;
    let mod2 = (fbm(q * 1.9 - vec2<f32>(sd, 8.1), 2.0) - 0.5) * 0.18;
    return f + mod1 + mod2;
}

@fragment
fn fs_ribbon(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));

    var p = frame_coords(pc) * P.scale;
    // бас слегка расширяет композицию — «дыхание»
    p = p / (1.0 + P.react_bass * P.bass * 0.18);

    var span = 2.8;
    var edge_sharp = 1.0;
    var light_dir = vec3<f32>(-0.45, -0.55, 0.70);

    if (v == 1) {
        // glass: крупнее, глаже, ярче блики
        span = 2.2;
        edge_sharp = 1.6;
    } else if (v == 2) {
        // wave: сильный горизонтальный ритм
        span = 3.2;
    } else if (v == 3) {
        // fold: угловатые складки
        span = 2.4;
        edge_sharp = 2.6;
        light_dir = vec3<f32>(-0.7, -0.3, 0.65);
    }

    var f: f32;
    if (v == 2) {
        // горизонтальные волны с медленным вертикальным дрейфом
        let q = p + vec2<f32>(P.time * 0.10, 0.0);
        f = q.y * 0.85
          + sin(q.x * 0.9 + sd) * 0.30 * P.warp
          + (fbm(q * 0.7 + vec2<f32>(sd, P.time * 0.05), 3.0) - 0.5) * 0.55 * P.warp;
    } else if (v == 3) {
        // складки: чередование плоских граней
        let q = p + vec2<f32>(P.time * 0.08, -P.time * 0.05);
        let r = rot2(q, 0.5 + sd * 0.2);
        f = abs(fract(r.x * 0.55 + r.y * 0.35) - 0.5) * 2.2 - 0.5
          + (fbm(q * 1.1 + sd, 2.0) - 0.5) * 0.5 * P.warp;
    } else {
        f = flow_field(p, sd);
    }

    let e = 2.0 / res.y * P.scale;
    let fx = flow_at(p, sd, v, e, true);
    let fy = flow_at(p, sd, v, e, false);
    let slope = vec2<f32>(fx - f, fy - f) / e;

    let t = clamp(f / span + 0.5, 0.0, 1.0);
    var col = palette_c(t);

    let lit = clamp(0.5 - slope.y * 0.028 - slope.x * 0.014, 0.0, 1.0);
    col = col * (0.74 + 0.46 * lit);

    let n = clamp(P.bands, 2.0, 14.0);
    for (var i = 0; i < 14; i = i + 1) {
        if (f32(i) >= n) { break; }
        let fi = (f32(i) + 0.5) / n;
        let edge_pos = (fi - 0.5) * span;
        let d = f - edge_pos;

        let in_layer = smoothstep(-0.03, 0.20 * edge_sharp, d)
                     * (1.0 - smoothstep(0.34, 0.70 * edge_sharp, d));
        col = mix(col, palette_c(t + 0.07) * 1.09, in_layer * 0.32);

        let hw = (0.055 + 0.055 * P.gloss) / edge_sharp;
        let edge = exp(-(d * d) / (hw * hw * 1.6));
        let facing = smoothstep(-2.0, 2.0, -slope.y);
        col = col + palette_raw(0.99) * edge * P.gloss * (0.30 + 0.70 * facing);

        let sd2 = d - hw * 2.2;
        let shade = exp(-(sd2 * sd2) / (hw * hw * 6.0));
        col = col * (1.0 - 0.13 * shade);
    }

    // блик на бит пробегает по кадру
    let flash = beat_flash();
    if (flash > 0.001) {
        let band = smoothstep(0.0, 0.35, abs(f - (P.beat_phase * 2.0 - 1.0) * span * 0.5));
        col = col + palette_raw(0.99) * flash * (1.0 - band) * 0.35;
    }

    let ripple = fbm(p * 4.0 + vec2<f32>(f * 3.0, -f * 1.2) + sd + P.time * 0.2, 3.0) - 0.5;
    col = col * (0.97 + 0.05 * ripple);

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}


/// Поле потока с выбором варианта (для численных производных).
fn flow_at(p: vec2<f32>, sd: f32, v: i32, _e: f32, _x: bool) -> f32 {
    if (v == 2) {
        let q = p + vec2<f32>(P.time * 0.10, 0.0);
        return q.y * 0.85
             + sin(q.x * 0.9 + sd) * 0.30 * P.warp
             + (fbm(q * 0.7 + vec2<f32>(sd, P.time * 0.05), 3.0) - 0.5) * 0.55 * P.warp;
    }
    if (v == 3) {
        let q = p + vec2<f32>(P.time * 0.08, -P.time * 0.05);
        let r = rot2(q, 0.5 + sd * 0.2);
        return abs(fract(r.x * 0.55 + r.y * 0.35) - 0.5) * 2.2 - 0.5
             + (fbm(q * 1.1 + sd, 2.0) - 0.5) * 0.5 * P.warp;
    }
    return flow_field(p, sd);
}
