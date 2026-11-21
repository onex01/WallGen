// Апскейл внутренней картинки на поверхность окна/обоев.
//
// Сцена рендерится в меньшем разрешении (`power.resolution_scale`), а этот
// проход растягивает её с линейной фильтрацией. Так на слабых GPU и телефонах
// нагрузка падает квадратично по площади, а картинка остаётся плавной.

@group(0) @binding(4) var samp: sampler;

@fragment
fn fs_blit(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let dst = max(P.resolution, vec2<f32>(1.0));
    let uv = pc.xy / dst;
    var c = textureSample(input_tex, samp, uv).rgb;
    // Внутренняя текстура уже в sRGB-байтах. Если цель — sRGB-поверхность,
    // декодируем, чтобы железо закодировало обратно без пересвета.
    if (P.encode_srgb > 0.5) {
        c = srgb_decode(c);
    }
    return vec4<f32>(c, 1.0);
}
