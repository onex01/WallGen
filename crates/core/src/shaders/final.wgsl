// Финальный проход: хроматическая аберрация, грейдинг, виньетка, зерно,
// sRGB-кодирование и дизеринг. Пишем в Rgba8Unorm (не sRGB) — кодируем сами.

@fragment
fn fs_final(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let res = P.resolution;
    let dims = vec2<i32>(res);
    let px = vec2<i32>(pc.xy);
    let uv = pc.xy / res;

    var col: vec3<f32>;
    if (P.chromatic > 0.0) {
        // аберрация растёт к краям кадра
        let q = uv * 2.0 - vec2<f32>(1.0);
        let amount = P.chromatic * dot(q, q) * 40.0;
        let off = vec2<i32>(i32(amount), 0);
        col = vec3<f32>(
            textureLoad(input_tex, clamp(px + off, vec2<i32>(0), dims - vec2<i32>(1)), 0).r,
            textureLoad(input_tex, px, 0).g,
            textureLoad(input_tex, clamp(px - off, vec2<i32>(0), dims - vec2<i32>(1)), 0).b,
        );
    } else {
        col = textureLoad(input_tex, clamp(px, vec2<i32>(0), dims - vec2<i32>(1)), 0).rgb;
    }

    col = adjust(col);

    // виньетка
    if (P.vignette > 0.0) {
        let q = uv * 2.0 - vec2<f32>(1.0);
        let r = length(q * vec2<f32>(0.92, 1.0));
        let v = 1.0 - P.vignette * smoothstep(0.35, 1.45, r);
        col = col * clamp(v, 0.0, 1.0);
    }

    // На Android/окне цель может быть уже в sRGB — тогда повторно не кодируем,
    // иначе получается пересвет и полосы на градиентах.
    var out_col = col;
    if (P.encode_srgb > 0.5) {
        out_col = srgb_encode(col);
    }

    // bloom: мягкое свечение из размытой копии
    if (P.bloom_strength > 0.0) {
        let b = textureLoad(bloom_tex, clamp(px, vec2<i32>(0), dims - vec2<i32>(1)), 0).rgb;
        let bl = dot(b, vec3<f32>(0.2126, 0.7152, 0.0722));
        // добавляем только яркие участки
        let mask = smoothstep(0.35, 0.95, bl);
        var bloom_col = b;
        if (P.encode_srgb > 0.5) {
            bloom_col = srgb_encode(b);
        }
        out_col = out_col + bloom_col * mask * P.bloom_strength;
    }

    // зерно (уже в sRGB-домене, чтобы быть равномерным в тенях)
    if (P.noise_amount > 0.0) {
        let gp = pc.xy / max(P.noise_size, 0.5);
        let g = noise2(gp) - 0.5;
        out_col = out_col + vec3<f32>(g) * (P.noise_amount * 24.0 / 255.0);
    }

    // дизеринг против бандинга
    if (P.dither > 0.5) {
        out_col = out_col + vec3<f32>((ign(pc.xy) - 0.5) / 255.0);
    }

    return vec4<f32>(clamp(out_col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
