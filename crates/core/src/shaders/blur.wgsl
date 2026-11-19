// Разделимое гауссово размытие в линейном пространстве (Rgba16Float).

@fragment
fn fs_blur(@builtin(position) pc: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(P.resolution);
    let px = vec2<i32>(pc.xy);

    let radius = P.blur_radius;
    if (radius < 0.5) {
        return textureLoad(input_tex, clamp(px, vec2<i32>(0), dims - vec2<i32>(1)), 0);
    }

    let sigma = max(radius * 0.5, 0.5);
    let taps = min(i32(ceil(sigma * 2.5)), 96);
    let dir = vec2<i32>(i32(sign(P.blur_dir.x)), i32(sign(P.blur_dir.y)));

    var sum = vec4<f32>(0.0);
    var wsum = 0.0;
    let inv2s2 = 1.0 / (2.0 * sigma * sigma);
    for (var i = -taps; i <= taps; i = i + 1) {
        let fi = f32(i);
        let w = exp(-fi * fi * inv2s2);
        let sp = clamp(px + dir * i, vec2<i32>(0), dims - vec2<i32>(1));
        sum = sum + textureLoad(input_tex, sp, 0) * w;
        wsum = wsum + w;
    }
    return sum / max(wsum, 1e-6);
}
