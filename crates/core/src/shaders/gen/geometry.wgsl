// Геометрия: сетки, орбиты, сакральная геометрия, схемы.
// Варианты: grid, orbits, sacred, circuit.




@fragment
fn fs_geometry(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));

    let p = frame_coords(pc);
    let k = clamp(P.scale, 0.25, 4.0);
    // вращение и «дыхание» от музыки
    let rot = P.time * (0.06 + 0.10 * P.react_bass * P.bass);
    let breathe = 1.0 + 0.10 * P.react_bass * P.bass + 0.05 * sin(P.time * 0.7);
    let q = rot2(p, rot) / (k * breathe);

    var glow = 0.0;
    var line_col = palette_c(0.85);

    if (v == 0) {
        // grid: наклонная сетка
        var r = rot2(q, 0.62 + sd * 0.05);
        let period = 0.24;
        let dx = abs(fract(r.x / period) - 0.5) * period;
        let dy = abs(fract(r.y / period) - 0.5) * period;
        let line_d = min(dx, dy);
        glow = glow_line(line_d, 9000.0) + glow_line(line_d, 900.0) * 0.18;
        line_col = palette_c(0.5 + 0.5 * sin(r.x * 0.20 + r.y * 0.10 + sd * 2.0));

    } else if (v == 1) {
        // orbits: эллиптические орбиты
        var acc = 0.0;
        for (var i = 0; i < 5; i = i + 1) {
            let fi = f32(i);
            let a = 0.28 + 0.22 * fi;
            let ecc = 0.55 + 0.3 * hash11(fi * 3.1 + sd);
            var r = q;
            r = rot2(r, fi * 0.7 + sd);
            let dd = abs(length(r * vec2<f32>(1.0, ecc)) - a);
            acc = acc + glow_line(dd, 3200.0) * (1.0 - fi * 0.12);
        }
        glow = acc;
        line_col = palette_c(clamp(length(q) * 0.4 + sd * 0.05, 0.0, 1.0));

    } else if (v == 2) {
        // sacred: вложенные многоугольники, ромб, центр
        var acc = 0.0;
        let sides = 6.0;
        for (var ring_i = 0; ring_i < 3; ring_i = ring_i + 1) {
            let rr = 0.18 + 0.20 * f32(ring_i);
            let rrot = sd + f32(ring_i) * 0.32 + rot * 0.5;
            var best = 1e9;
            for (var i = 0; i < 8; i = i + 1) {
                if (f32(i) >= sides) { break; }
                let a0 = f32(i) / sides * 6.2831853 + rrot;
                let a1 = f32(i + 1) / sides * 6.2831853 + rrot;
                let pa = vec2<f32>(cos(a0), sin(a0)) * rr;
                let pb = vec2<f32>(cos(a1), sin(a1)) * rr;
                best = min(best, sd_segment(q, pa, pb));
            }
            acc = acc + glow_line(best, 9000.0) + glow_line(best, 900.0) * 0.14;
        }
        let box_d = sd_box_line(rot2(q, 0.7854), vec2<f32>(0.42, 0.42));
        acc = acc + glow_line(abs(box_d), 6000.0);
        acc = acc + glow_line(abs(length(q) - 0.06), 20000.0) * 1.4;
        glow = acc;
        line_col = palette_c(0.62 + 0.28 * sin(atan2(q.y, q.x) * 1.5 + sd));

    } else {
        // circuit: печатная плата
        var r = q * 1.1;
        r = vec2<f32>(floor(r.x * 3.0) / 3.0, floor(r.y * 3.0) / 3.0) + fract(r) * 0.6;
        let cell = 0.33;
        let gx = abs(fract(r.x / cell) - 0.5) * cell;
        let gy = abs(fract(r.y / cell) - 0.5) * cell;
        let trace = min(gx, gy);
        let node = hash21(floor(r / cell) + sd);
        glow = glow_line(trace, 7000.0) * smoothstep(0.45, 0.8, node)
             + glow_line(length(fract(r / cell) - 0.5) * cell, 14000.0) * smoothstep(0.75, 0.95, node) * 1.6;
        line_col = palette_c(0.55 + 0.35 * node);
    }

    let haze = fbm(p * 1.2 + sd, 3.0);
    var col = palette_raw(0.02) + palette_c(0.3) * haze * 0.09;

    let boost = 1.0 + beat_flash() * 0.9;
    col = col + line_col * glow * (0.30 + 0.9 * P.gloss) * boost;
    col = col + palette_raw(0.98) * pow(glow, 4.0) * 0.6 * boost;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}

