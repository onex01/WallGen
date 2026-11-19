// Минимализм: планета, кольцо, затмение, луна.
// Варианты: planet, ring, eclipse, moon.


@fragment
fn fs_celestial(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));

    // лёгкий параллакс камеры от музыки
    var p = frame_coords(pc);
    p = p + vec2<f32>(sin(P.time * 0.11), cos(P.time * 0.09)) * 0.03 * (1.0 + P.react_bass);

    let bg_t = smoothstep(-1.2, 1.2, p.y + (fbm(p * 0.6 + sd, 2.0) - 0.5) * 0.5);
    var col = palette_c(bg_t * 0.65 + 0.02);

    let rnd = hash22(vec2<f32>(sd, 4.7));
    var center = vec2<f32>((rnd.x - 0.5) * 1.2, (rnd.y - 0.5) * 0.7);
    var radius = 0.42 + 0.22 * hash21(vec2<f32>(sd + 3.0, 8.1));
    radius = radius / max(P.scale, 0.2);
    radius = radius * (1.0 + P.react_bass * P.bass * 0.10);

    if (v == 1) {
        // ring: маленькая планета и крупное кольцо
        radius = radius * 0.55;
    } else if (v == 2) {
        // eclipse: светящийся диск за чёрным
        center = vec2<f32>(0.0, 0.05);
        radius = radius * 1.25;
    } else if (v == 3) {
        // moon: крупный мягкий диск с кратерной текстурой
        radius = radius * 1.5;
        center = center * 0.4;
    }

    let d = circle_sdf(p, center, radius);

    let glow = exp(-max(d, 0.0) * (5.5 + 6.0 * (1.0 - P.gloss)));
    col = col + palette_c(0.72) * glow * (0.18 + 0.5 * P.gloss + beat_flash() * 0.35);

    let inside = smoothstep(0.015, -0.015, d);

    if (v == 2) {
        // eclipse: тёмный диск с яркой короной
        let corona = exp(-abs(d) * 26.0) * (0.6 + beat_flash());
        col = col + palette_c(0.95) * corona * 1.3;
        col = mix(col, vec3<f32>(0.01), inside * 0.95);
        let stars = smoothstep(0.9975, 1.0, hash21(floor(p * 300.0) + sd));
        col = col + vec3<f32>(stars) * 0.8 * (1.0 - inside);

    } else if (v == 3) {
        // moon: диск с кратерами и мягким терминатором
        let local = (p - center) / radius;
        let craters = fbm(local * 3.2 + sd, 4.0);
        var surf = palette_c(clamp(0.55 + 0.35 * (craters - 0.5), 0.0, 1.0));
        let term = smoothstep(-0.9, 0.5, dot(normalize(local + vec2<f32>(1e-5)), normalize(vec2<f32>(-0.6, 0.8))));
        surf = surf * (0.18 + 0.95 * term);
        let rim = exp(-abs(d + 0.01) * 110.0) * inside;
        surf = surf + palette_c(0.9) * rim * 0.35;
        col = mix(col, surf, inside);
        let stars = smoothstep(0.998, 1.0, hash21(floor(p * 280.0) + sd));
        col = col + vec3<f32>(stars) * 0.7 * (1.0 - inside);

    } else {
        // planet / ring
        let local = (p - center) / radius;
        let sphere = pow(clamp(1.0 - length(local), 0.0, 1.0), 0.55);
        let term = smoothstep(-0.85, 0.55, dot(normalize(local + vec2<f32>(1e-5)), normalize(vec2<f32>(-0.6, 0.8))));
        var planet = palette_c(clamp(sphere * 0.9 + 0.08, 0.0, 1.0));
        planet = planet * (0.25 + 0.95 * term);
        let rim = exp(-abs(d + 0.012) * 90.0) * inside;
        planet = planet + palette_c(0.9) * rim * 0.5;
        col = mix(col, planet, inside);

        if (typeof_ring(v)) {
            var q = p - center;
            q = vec2<f32>(q.x * 0.945 - q.y * 0.334, q.x * 0.334 + q.y * 0.945);
            q.y = q.y / (0.16 * (1.0 + 0.3 * P.react_bass * P.bass));
            var ring_r = radius * 1.5;
            if (v == 1) { ring_r = radius * 3.1; }
            let ring_d = abs(length(q) - ring_r) - 0.010;
            let ring = smoothstep(0.025, -0.005, ring_d);
            col = col + palette_c(0.95) * ring * (1.0 - inside) * (0.35 + 0.5 * P.gloss);
        }

        let stars = smoothstep(0.9975, 1.0, hash21(floor(p * 260.0) + sd));
        col = col + vec3<f32>(stars) * 0.9 * (1.0 - inside);
    }

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}

fn typeof_ring(v: i32) -> bool {
    return v == 0 || v == 1;
}
