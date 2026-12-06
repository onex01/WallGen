// Общие объявления для всех проходов.
// Этот файл конкатенируется с шейдерами генераторов, blur и final.

struct Params {
    resolution: vec2<f32>,
    time: f32,
    seed: u32,

    scale: f32,
    warp: f32,
    detail: f32,
    contrast: f32,

    noise_amount: f32,
    blur_radius: f32,
    vignette: f32,
    chromatic: f32,

    bloom: f32,
    brightness: f32,
    saturation: f32,
    hue_shift: f32,

    blur_dir: vec2<f32>,
    bands: f32,
    gloss: f32,

    noise_size: f32,
    dither: f32,
    bloom_radius: f32,
    bloom_strength: f32,

    // --- звук
    bass: f32,
    mid: f32,
    treble: f32,
    level: f32,

    beat: f32,
    beat_phase: f32,
    silence: f32,
    anim_speed: f32,

    // --- вариант и глубина реакции
    variant: f32,
    react_bass: f32,
    react_beat: f32,
    react_treble: f32,

    // 1.0 — кодируем sRGB сами (цель не-sRGB), 0.0 — цель уже sRGB
    encode_srgb: f32,
    /// Размер входной текстуры финального прохода (может быть меньше кадра
    /// при `power.resolution_scale`). Два f32, а не vec2: так раскладка
    /// совпадает с Rust без лишнего выравнивания.
    src_w: f32,
    src_h: f32,
    pad_srgb2: f32,
}

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var palette_tex: texture_2d<f32>;
@group(0) @binding(2) var input_tex: texture_2d<f32>;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VOut {
    var corners = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VOut;
    out.pos = vec4<f32>(corners[idx], 0.0, 1.0);
    return out;
}

// ---------------------------------------------------------------- палитра

fn palette_raw(t: f32) -> vec3<f32> {
    let i = clamp(i32(round(t * 255.0)), 0, 255);
    return textureLoad(palette_tex, vec2<i32>(i, 0), 0).rgb;
}

fn palette_c(t0: f32) -> vec3<f32> {
    let t = clamp((t0 - 0.5) * P.contrast + 0.5, 0.0, 1.0);
    return palette_raw(t);
}

// ---------------------------------------------------------------- шум

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453123);
}

// Смешиваем seed в целочисленном домене: преобразование больших u32 в f32
// теряет младшие биты и делало соседние seed одинаковыми.
fn seed_offset(seed: u32) -> f32 {
    var x = seed;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return f32(x >> 8u) * (1.0 / 16777216.0);
}

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + dot(p3, vec3<f32>(p3.y, p3.z, p3.x) + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(hash21(p), hash21(p + vec2<f32>(17.31, 9.17)));
}

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let n000 = hash31(i);
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let x00 = mix(n000, n100, u.x);
    let x10 = mix(n010, n110, u.x);
    let x01 = mix(n001, n101, u.x);
    let x11 = mix(n011, n111, u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn fbm(p_in: vec2<f32>, octaves: f32) -> f32 {
    var p = p_in;
    var amp = 0.5;
    var sum = 0.0;
    var norm = 0.0;
    let oct = i32(clamp(octaves, 1.0, 8.0));
    for (var i = 0; i < 8; i = i + 1) {
        if (i >= oct) { break; }
        sum = sum + amp * noise2(p);
        norm = norm + amp;
        p = vec2<f32>(p.x * 1.62 - p.y * 1.18, p.x * 1.18 + p.y * 1.62) + vec2<f32>(7.3, 11.1);
        amp = amp * 0.5;
    }
    return sum / max(norm, 1e-5);
}

/// fbm с «энергией»: высокие частоты усиливаются музыкой.
fn fbm_energy(p: vec2<f32>, octaves: f32) -> f32 {
    var p2 = p;
    var amp = 0.5;
    var sum = 0.0;
    var norm = 0.0;
    let oct = i32(clamp(octaves, 1.0, 8.0));
    for (var i = 0; i < 8; i = i + 1) {
        if (i >= oct) { break; }
        let detail_boost = 1.0 + P.react_treble * P.treble * 1.4 * (f32(i) / max(octaves, 1.0));
        sum = sum + amp * detail_boost * noise2(p2);
        norm = norm + amp * detail_boost;
        p2 = vec2<f32>(p2.x * 1.62 - p2.y * 1.18, p2.x * 1.18 + p2.y * 1.62) + vec2<f32>(7.3, 11.1);
        amp = amp * 0.5;
    }
    return sum / max(norm, 1e-5);
}

// ---------------------------------------------------------------- цвет

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_decode(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn hue_rotate(c: vec3<f32>, turns: f32) -> vec3<f32> {
    let k = vec3<f32>(0.57735026919, 0.57735026919, 0.57735026919);
    let a = turns * 6.28318530718;
    let ca = cos(a);
    let sa = sin(a);
    return c * ca + cross(k, c) * sa + k * dot(k, c) * (1.0 - ca);
}

fn adjust(c: vec3<f32>) -> vec3<f32> {
    var o = c;
    if (P.hue_shift != 0.0) {
        o = hue_rotate(o, P.hue_shift);
    }
    let l = dot(o, vec3<f32>(0.2126, 0.7152, 0.0722));
    o = mix(vec3<f32>(l), o, P.saturation);
    return max(o * P.brightness, vec3<f32>(0.0));
}

// interleaved gradient noise — хорош для дизеринга
fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// ---------------------------------------------------------------- помощники

/// Координаты кадра: короткая сторона = 2.0, начало в центре.
fn frame_coords(pc: vec4<f32>) -> vec2<f32> {
    let uv = pc.xy / P.resolution;
    let asp = P.resolution.x / P.resolution.y;
    return (uv - vec2<f32>(0.5)) * vec2<f32>(asp, 1.0) * 2.0;
}

/// Вспышка на бит: короткий импульс, гаснет к концу фазы.
fn beat_flash() -> f32 {
    let decay = pow(1.0 - P.beat_phase, 3.0);
    return P.beat * decay * P.react_beat;
}

/// Дышащая энергия: общий уровень звука.
fn audio_energy() -> f32 {
    return clamp(P.level * 0.6 + P.bass * 0.4, 0.0, 1.5);
}

// ---------------------------------------------------------------- геометрия

fn rot2(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

fn circle_sdf(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    return length(p - c) - r;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h) - 0.002;
}

fn sd_box_line(p: vec2<f32>, half: vec2<f32>) -> f32 {
    let d = abs(p) - half;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

fn glow_line(d: f32, sharpness: f32) -> f32 {
    return exp(-d * d * sharpness);
}

/// Гладкий спектральный цвет по фазе 0..1.
fn spectrum(t: f32) -> vec3<f32> {
    let a = t * 6.2831853;
    return vec3<f32>(
        0.5 + 0.5 * cos(a),
        0.5 + 0.5 * cos(a + 2.094),
        0.5 + 0.5 * cos(a + 4.188),
    );
}

fn hex_coords(p: vec2<f32>) -> vec2<f32> {
    let size = vec2<f32>(1.0, 1.7320508);
    var q = p / size;
    let r = vec2<f32>(floor(q.x), round(q.y));
    q.x = q.x - r.x;
    q.y = q.y - r.y;
    if (q.x > 0.5) {
        q.x = q.x - 1.0;
        if (q.y < -0.5) { q.y = q.y + 1.0; }
        if (q.y > 0.5) { q.y = q.y - 1.0; }
    }
    return vec2<f32>(q.x, q.y) * size;
}
