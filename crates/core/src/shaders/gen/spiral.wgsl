// Вихри и галактики.
// Варианты: galaxy, vortex, shell, whirl.

@fragment
fn fs_spiral(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let sd = f32(P.seed) * 0.0173;
    let v = i32(round(P.variant));
    let t = P.time;

    var p = frame_coords(pc) * P.scale;
    p = p / (1.0 + P.react_bass * P.bass * 0.12);

    let r = length(p);
    let ang = atan2(p.y, p.x);

    var col: vec3<f32>;

    if (v == 1) {
        // vortex: спиральный вихрь из линий
        let arms = clamp(P.bands, 2.0, 10.0);
        let twist = ang * 1.0 + r * 2.8 - t * 0.35;
        let s = abs(fract(twist / 6.2831853 * arms) - 0.5);
        let line = exp(-s * s * 2600.0);
        let falloff = exp(-r * 1.1);
        let hue = fract(ang / 6.2831853 + r * 0.2 + t * 0.03);
        col = palette_c(0.05) * 0.8
            + palette_c(hue) * line * falloff * 1.6
            + palette_raw(0.95) * line * falloff * 0.5;

    } else if (v == 2) {
        // shell: раковины / концентрические спирали
        let twist = ang / 6.2831853 * clamp(P.bands, 2.0, 12.0) + r * 6.0 - t * 0.4;
        let s = abs(fract(twist) - 0.5);
        let line = exp(-s * s * 3000.0);
        let bands = sin(r * 22.0 - t * 1.1) * 0.5 + 0.5;
        let falloff = smoothstep(1.6, 0.0, r);
        col = palette_c(0.1 + 0.55 * bands) * (0.35 + 0.65 * falloff);
        col = col + palette_c(0.9) * line * falloff * 1.2;
        col = col + palette_raw(0.98) * pow(line * falloff, 2.0) * 0.6;

    } else if (v == 3) {
        // whirl: турбулентная спираль (доменный вихрь)
        var q = p;
        q = rot2(q, r * 1.3 - t * 0.25);
        let n = fbm_energy(q * 1.6 + vec2<f32>(sd, t * 0.07), clamp(P.detail, 2.0, 6.0));
        let spiral = sin(ang * 2.0 + r * 5.0 - t * 0.9) * 0.5 + 0.5;
        let m = clamp(n * 0.7 + spiral * 0.4, 0.0, 1.0);
        col = palette_c(m);
        col = col * (0.45 + 0.85 * smoothstep(1.8, 0.0, r));
        col = col + palette_c(0.9) * pow(m, 4.0) * 0.6;

    } else {
        // galaxy: диск с рукавами, ядро и звёзды
        let arms = clamp(P.bands, 2.0, 8.0);
        // логарифмическая спираль
        let log_r = max(r, 0.001);
        let spiral = sin(arms * ang + log(log_r) * 6.0 - t * 0.25) * 0.5 + 0.5;
        let arm_band = pow(spiral, 2.5);

        let disc = exp(-r * 2.2);
        let core = exp(-r * r * 22.0);

        let haze = fbm_energy(vec2<f32>(ang * 2.0, r * 3.0) + vec2<f32>(sd, t * 0.05), 4.0);

        col = palette_c(0.08) * 0.6;
        col = col + palette_c(0.55) * disc * (0.35 + 0.7 * arm_band) * 1.2;
        col = col + palette_c(0.95) * core * 2.2;
        col = col * (0.75 + 0.5 * haze);

        // звёзды на диске
        let stars = smoothstep(0.997, 1.0, hash21(floor(p * 320.0) + sd));
        col = col + palette_raw(0.99) * stars * disc * 1.5 * (1.0 + beat_flash());

        // тёмный космос по краям
        col = col * smoothstep(2.4, 0.6, r);

        // внешнее свечение
        let glow = exp(-r * 1.2) * 0.15;
        col = col + palette_c(0.7) * glow * (1.0 + beat_flash() * 0.5);

        return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
    }

    // общий виньетко-подобный спад
    col = col * smoothstep(2.2, 0.4, r) * 1.1;
    col = col + palette_raw(0.96) * beat_flash() * 0.25;

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}

