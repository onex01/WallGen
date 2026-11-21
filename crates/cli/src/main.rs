use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use wallgen_audio::{Analyzer, WavSource};
use wallgen_core::i18n::{tr, trf};
use wallgen_core::recipe::{self, AudioSourceKind, GeneratorKind, Recipe};
use wallgen_core::{Gpu, Renderer, export, palette, template};

#[derive(Parser)]
#[command(name = "wallgen", version, about = tr("Генератор абстрактных обоев: статика, анимация, реакция на музыку"))]
struct Cli {
    /// Язык интерфейса: ru, en (по умолчанию — из локали системы)
    #[arg(long, global = true, value_name = tr("КОД"))]
    lang: Option<String>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Открыть графический редактор (по умолчанию)
    Gui,
    /// Живые обои на рабочем столе
    Live(LiveArgs),
    /// Автозапуск живых обоев при входе в систему
    #[command(subcommand)]
    Autostart(AutostartCmd),
    /// Сгенерировать обои (PNG)
    Gen(GenArgs),
    /// Пакетная генерация серии картинок
    Batch(BatchArgs),
    /// Анимированное видео (MP4) или кадры
    Video(VideoArgs),
    /// Список генераторов, палитр, пресетов и шаблонов
    List,
    /// Список шаблонов
    Templates(TemplatesArgs),
    /// Показать рецепт в виде TOML
    Show(ShowArgs),
    /// Информация о GPU и доступных аудио-устройствах
    Info,
    /// Работа с палитрами
    #[command(subcommand)]
    Palette(PaletteCmd),
    /// Разобрать аудиофайл и напечатать реакцию (для отладки)
    AudioInfo(AudioInfoArgs),
    /// Собрать превью-лист шаблонов (контактный лист)
    ContactSheet(ContactSheetArgs),
}

#[derive(clap::Args)]
struct LiveArgs {
    /// TOML-рецепт (по умолчанию — сохранённый приложением live.toml)
    #[arg(short, long)]
    recipe: Option<PathBuf>,
    /// Жёстко задать частоту кадров
    #[arg(long)]
    fps: Option<u32>,
    /// Сохранить один кадр в PNG и выйти (отладка)
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Остановить запущенные обои
    #[arg(long)]
    stop: bool,
    /// Показать состояние
    #[arg(long)]
    status: bool,
    /// Работать в текущем процессе (так запускает systemd и автозапуск)
    #[arg(long)]
    foreground: bool,
    /// Не печатать приветствие
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Subcommand)]
enum AutostartCmd {
    /// Включить автозапуск
    Enable,
    /// Выключить автозапуск
    Disable,
    /// Показать состояние
    Status,
}

#[derive(clap::Args)]
struct GenArgs {
    /// Шаблон: wallgen templates
    #[arg(short = 't', long)]
    template: Option<String>,
    /// Пресет: flow, aurora, sunset, marble, neon, celestial, geometry
    #[arg(short, long)]
    preset: Option<String>,
    /// Файл рецепта TOML
    #[arg(short, long)]
    recipe: Option<PathBuf>,
    /// Тип генерации
    #[arg(short, long)]
    generator: Option<String>,
    /// Вариант внутри генератора (0..3)
    #[arg(long)]
    variant: Option<u32>,
    /// Сид
    #[arg(short, long)]
    seed: Option<u32>,
    /// Размер: 2560x1440, 5120x2880, 1080x2400
    #[arg(long)]
    size: Option<String>,
    /// Палитра по имени или список hex через запятую
    #[arg(short = 'c', long)]
    palette: Option<String>,
    /// Быстрый черновик 1280x720
    #[arg(long)]
    preview: bool,
    /// Сила зерна
    #[arg(long)]
    noise: Option<f32>,
    /// Радиус размытия в пикселях
    #[arg(long)]
    blur: Option<f32>,
    /// Сила виньетки 0..1
    #[arg(long)]
    vignette: Option<f32>,
    /// Куда сохранить PNG
    #[arg(short, long)]
    out: Option<PathBuf>,
    /// Переопределить любое поле рецепта: --set generator.seed=7
    #[arg(long = "set", value_name = "KEY=VALUE")]
    set: Vec<String>,
    /// Сохранить итоговый рецепт
    #[arg(long)]
    save_recipe: Option<PathBuf>,
    /// Кадр анимации: время в секундах
    #[arg(long, default_value_t = 0.0)]
    at: f32,
}

#[derive(clap::Args)]
struct BatchArgs {
    #[arg(short = 't', long)]
    template: Option<String>,
    #[arg(short, long)]
    preset: Option<String>,
    #[arg(short, long)]
    recipe: Option<PathBuf>,
    #[arg(short, long)]
    generator: Option<String>,
    /// Сколько картинок
    #[arg(short = 'n', long, default_value_t = 10)]
    count: u32,
    /// Начальный сид
    #[arg(long, default_value_t = 1)]
    seed_start: u32,
    /// Перемешать сиды детерминированно
    #[arg(long)]
    seed_random: bool,
    #[arg(long)]
    size: Option<String>,
    #[arg(short = 'c', long)]
    palette: Option<String>,
    #[arg(long, default_value = "wallpapers")]
    out_dir: PathBuf,
    #[arg(long = "set", value_name = "KEY=VALUE")]
    set: Vec<String>,
}

#[derive(clap::Args)]
struct VideoArgs {
    #[arg(short = 't', long)]
    template: Option<String>,
    #[arg(short, long)]
    preset: Option<String>,
    #[arg(short, long)]
    recipe: Option<PathBuf>,
    #[arg(short, long)]
    generator: Option<String>,
    #[arg(long)]
    variant: Option<u32>,
    #[arg(short, long)]
    seed: Option<u32>,
    #[arg(long)]
    size: Option<String>,
    #[arg(short = 'c', long)]
    palette: Option<String>,
    /// Длительность в секундах
    #[arg(short, long, default_value_t = 8.0)]
    duration: f32,
    /// Кадров в секунду
    #[arg(long, default_value_t = 30)]
    fps: u32,
    /// WAV для реакции на музыку
    #[arg(short, long)]
    audio: Option<PathBuf>,
    /// Матчить mp4 с этим треком (обычно тот же, что --audio)
    #[arg(long)]
    mux_audio: bool,
    /// Выход: .mp4 (через ffmpeg) или папка для PNG-кадров
    #[arg(short, long)]
    out: Option<PathBuf>,
    #[arg(long = "set", value_name = "KEY=VALUE")]
    set: Vec<String>,
}

#[derive(clap::Args)]
struct TemplatesArgs {
    /// Фильтр по категории: flow, ink, neon, space, pattern
    #[arg(short, long)]
    category: Option<String>,
}

#[derive(clap::Args)]
struct ShowArgs {
    #[arg(short = 't', long)]
    template: Option<String>,
    #[arg(short, long)]
    preset: Option<String>,
    #[arg(short, long)]
    recipe: Option<PathBuf>,
}

#[derive(Subcommand)]
enum PaletteCmd {
    /// Извлечь палитру из картинки
    Extract(ExtractArgs),
    /// Список встроенных палитр
    List,
}

#[derive(clap::Args)]
struct ExtractArgs {
    image: PathBuf,
    #[arg(short, long, default_value_t = 6)]
    count: usize,
    #[arg(long)]
    toml: bool,
    #[arg(short, long)]
    out: Option<PathBuf>,
}

#[derive(clap::Args)]
struct AudioInfoArgs {
    /// WAV-файл
    file: PathBuf,
    /// Сколько строк в секунду печатать
    #[arg(long, default_value_t = 10)]
    rate: u32,
}

#[derive(clap::Args)]
struct ContactSheetArgs {
    /// Куда сохранить
    #[arg(short, long, default_value = "docs/styles.png")]
    out: PathBuf,
    /// Размер одной миниатюры
    #[arg(long, default_value = "400x225")]
    thumb: String,
    /// Только эта категория
    #[arg(short, long)]
    category: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    // язык: флаг важнее окружения
    match cli.lang.as_deref() {
        Some(code) => match wallgen_core::i18n::Lang::parse(code) {
            Some(lang) => wallgen_core::i18n::set_lang(lang),
            None => anyhow::bail!(trf(
                "неизвестный язык `{code}`: доступны ru, en",
                &[("code", code.to_string())],
            )),
        },
        None => wallgen_core::i18n::set_lang(wallgen_core::i18n::Lang::detect()),
    }

    match cli.command {
        None | Some(Command::Gui) => {
            hide_console_if_owned();
            wallgen_app::run()
        }
        Some(Command::Live(args)) => live_cmd(args),
        Some(Command::Autostart(cmd)) => autostart_cmd(cmd),
        Some(Command::Gen(args)) => generate_cmd(args),
        Some(Command::Batch(args)) => batch(args),
        Some(Command::Video(args)) => video(args),
        Some(Command::List) => list(),
        Some(Command::Templates(args)) => templates(args),
        Some(Command::Show(args)) => show(args),
        Some(Command::Info) => info(),
        Some(Command::Palette(cmd)) => match cmd {
            PaletteCmd::Extract(args) => extract_palette(args),
            PaletteCmd::List => {
                for name in palette::Palette::names() {
                    let p = palette::Palette::find(name).unwrap();
                    let sw: Vec<String> = p.stops.iter().map(|c| format!("#{:06x}", c)).collect();
                    println!("{:<10} {}", name, sw.join(" "));
                }
                Ok(())
            }
        },
        Some(Command::AudioInfo(args)) => audio_info(args),
        Some(Command::ContactSheet(args)) => contact_sheet(args),
    }
}

// ---------------------------------------------------------------- живые обои

fn live_cmd(args: LiveArgs) -> Result<()> {
    use wallgen_live::manage;

    if args.status {
        match manage::running_pid() {
            Some(pid) => {
                println!("{}", trf("живые обои запущены (pid {pid})", &[("pid", pid.to_string())]));
                println!(
                    "{}",
                    trf(
                        "рецепт: {}",
                        &[("", manage::recipe_path().display().to_string())],
                    )
                );
            }
            None => println!("{}", tr("живые обои не запущены")),
        }
        return Ok(());
    }

    if args.stop {
        match manage::stop()? {
            true => println!("{}", tr("живые обои остановлены")),
            false => println!("{}", tr("живые обои не были запущены")),
        }
        return Ok(());
    }

    // уже запущены — второй экземпляр не нужен
    if let Some(pid) = manage::running_pid() {
        if !args.foreground {
            println!(
                "{}",
                trf("живые обои уже запущены (pid {pid})", &[("pid", pid.to_string())]),
            );
            return Ok(());
        }
        anyhow::bail!(trf(
            "живые обои уже запущены (pid {pid}); сначала: wallgen live --stop",
            &[("pid", pid.to_string())],
        ));
    }

    // без --foreground запускаем отдельный процесс и сразу выходим
    if !args.foreground {
        let pid = manage::spawn_background(args.recipe.as_deref())?;
        println!("{}", trf("живые обои запущены (pid {pid})", &[("pid", pid.to_string())]));
        println!(
            "{}",
            trf("лог: {}", &[("", manage::log_path().display().to_string())]),
        );
        return Ok(());
    }

    manage::ensure_config_dir()?;
    manage::write_pid()?;

    let recipe_path = args.recipe.clone().or_else(wallgen_live::default_recipe_path);
    let recipe = wallgen_live::load_recipe_quiet(recipe_path.clone(), args.quiet)?;

    let config = wallgen_live::LiveConfig {
        recipe,
        recipe_path,
        output: args.output,
        fps_override: args.fps,
        quiet: args.quiet,
    };

    let result = wallgen_live::run(config);
    manage::remove_pid();
    result
}

fn autostart_cmd(cmd: AutostartCmd) -> Result<()> {
    use wallgen_live::manage;
    match cmd {
        AutostartCmd::Enable => {
            let s = manage::autostart_enable()?;
            println!(
                "{}",
                trf("автозапуск включён: {}", &[("", s.mechanism)]),
            );
            if let Some(path) = s.location {
                println!("  {path}");
            }
            Ok(())
        }
        AutostartCmd::Disable => {
            let s = manage::autostart_disable()?;
            println!(
                "{}",
                trf("автозапуск выключен ({})", &[("", s.mechanism)]),
            );
            Ok(())
        }
        AutostartCmd::Status => {
            let s = manage::autostart_status();
            println!(
                "{}",
                trf(
                    "автозапуск: {} ({})",
                    &[
                        (
                            "",
                            if s.enabled {
                                tr("включён").to_string()
                            } else {
                                tr("выключен").to_string()
                            },
                        ),
                        ("", s.mechanism),
                    ],
                )
            );
            if let Some(path) = s.location {
                println!("  {path}");
            }
            Ok(())
        }
    }
}

/// Скрыть консоль, если она принадлежит только этому процессу.
///
/// Если `wallgen gui` запущен из cmd/PowerShell, консоль чужая — её не трогаем,
/// иначе пропадут сообщения пользователя.
#[cfg(windows)]
fn hide_console_if_owned() {
    use windows::Win32::System::Console::{FreeConsole, GetConsoleProcessList, GetConsoleWindow};
    unsafe {
        if GetConsoleWindow().is_invalid() {
            return;
        }
        let mut pids = [0u32; 4];
        let count = GetConsoleProcessList(&mut pids);
        if count == 1 {
            let _ = FreeConsole();
        }
    }
}

#[cfg(not(windows))]
fn hide_console_if_owned() {}

// ---------------------------------------------------------------- загрузка рецепта

fn base_recipe(
    template_slug: &Option<String>,
    preset: &Option<String>,
    path: &Option<PathBuf>,
) -> Result<Recipe> {
    if let Some(slug) = template_slug {
        return Ok(template::get(slug)?.recipe);
    }
    match (path, preset) {
        (Some(p), _) => {
            let src = std::fs::read_to_string(p)
                .with_context(|| trf("не удалось прочитать {}", &[("", p.display().to_string())]))?;
            Recipe::from_toml(&src)
        }
        (None, Some(name)) => recipe::preset(name),
        (None, None) => Ok(Recipe::default()),
    }
}

fn apply_common(
    recipe: &mut Recipe,
    generator: &Option<String>,
    variant: Option<u32>,
    seed: Option<u32>,
    size: &Option<String>,
    palette_name: &Option<String>,
    set: &[String],
) -> Result<()> {
    if let Some(name) = generator {
        recipe.generator.kind = GeneratorKind::parse(name).with_context(|| {
            trf(
                "неизвестный генератор `{name}`; доступны: {}",
                &[
                    ("name", name.to_string()),
                    ("", GeneratorKind::ALL.map(|k| k.name()).join(", ")),
                ],
            )
        })?;
        // вариант по умолчанию — 0
        if variant.is_none() {
            recipe.generator.variant = 0;
        }
    }
    if let Some(v) = variant {
        recipe.generator.variant = v;
    }
    if let Some(s) = seed {
        recipe.generator.seed = s;
    }
    if let Some(s) = size {
        let (w, h) = parse_size(s)?;
        recipe.output.width = w;
        recipe.output.height = h;
    }
    if let Some(p) = palette_name {
        recipe.colors.palette = palette_spec(p)?;
    }
    for assignment in set {
        recipe.set(assignment)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- команды

fn generate_cmd(args: GenArgs) -> Result<()> {
    let mut recipe = base_recipe(&args.template, &args.preset, &args.recipe)?;
    apply_common(
        &mut recipe,
        &args.generator,
        args.variant,
        args.seed,
        &args.size,
        &args.palette,
        &args.set,
    )?;

    if args.preview {
        recipe.output.width = 1280;
        recipe.output.height = 720;
    }
    if let Some(v) = args.noise {
        recipe.noise.amount = v;
    }
    if let Some(v) = args.blur {
        recipe.blur.radius = v;
    }
    if let Some(v) = args.vignette {
        recipe.post.vignette = v;
    }
    recipe.validate()?;

    if let Some(path) = &args.save_recipe {
        std::fs::write(path, recipe.to_toml()?)
            .with_context(|| trf("не удалось записать {}", &[("", path.display().to_string())]))?;
    }

    let gpu = Gpu::new_headless()?;
    print_gpu(&gpu);
    let mut renderer = Renderer::new(gpu, recipe.output.width, recipe.output.height)?;

    let out = args.out.unwrap_or_else(|| {
        export::default_path(
            recipe.generator.kind.name(),
            recipe.generator.seed,
            recipe.output.width,
            recipe.output.height,
        )
    });

    println!(
        "{}",
        trf(
            "Рендер {}x{}, {}[{}], seed {}…",
            &[
                ("", recipe.output.width.to_string()),
                ("", recipe.output.height.to_string()),
                ("", recipe.generator.kind.name().to_string()),
                ("", recipe.generator.variant.to_string()),
                ("", recipe.generator.seed.to_string()),
            ],
        )
    );
    let started = Instant::now();
    let pixels = renderer.render_at(&recipe, args.at)?;
    export::save_png(&out, recipe.output.width, recipe.output.height, &pixels)?;
    println!(
        "{}",
        trf(
            "Готово за {:.2} с → {}",
            &[
                ("", format!("{:.2}", started.elapsed().as_secs_f32())),
                ("", out.display().to_string()),
            ],
        )
    );
    Ok(())
}

fn batch(args: BatchArgs) -> Result<()> {
    let mut recipe = base_recipe(&args.template, &args.preset, &args.recipe)?;
    apply_common(
        &mut recipe,
        &args.generator,
        None,
        None,
        &args.size,
        &args.palette,
        &args.set,
    )?;

    let gpu = Gpu::new_headless()?;
    print_gpu(&gpu);
    let mut renderer = Renderer::new(gpu, recipe.output.width, recipe.output.height)?;
    std::fs::create_dir_all(&args.out_dir)?;

    let started = Instant::now();
    for i in 0..args.count {
        let seed = if args.seed_random {
            seed_mix(args.seed_start, i)
        } else {
            args.seed_start.wrapping_add(i)
        };
        recipe.generator.seed = seed;
        recipe.validate()?;
        let path = args
            .out_dir
            .join(format!("{}-{:08x}.png", recipe.generator.kind.name(), seed));
        let pixels = renderer.render(&recipe)?;
        export::save_png(&path, recipe.output.width, recipe.output.height, &pixels)?;
        println!("  [{}/{}] {}", i + 1, args.count, path.display());
    }
    let elapsed = started.elapsed().as_secs_f32();
    println!(
        "{}",
        trf(
            "Готово: {} шт. за {elapsed:.1} с ({:.2} с/шт.)",
            &[
                ("", args.count.to_string()),
                ("elapsed", format!("{:.1}", elapsed)),
                ("", format!("{:.2}", elapsed / args.count.max(1) as f32)),
            ],
        )
    );
    Ok(())
}

fn video(args: VideoArgs) -> Result<()> {
    let mut recipe = base_recipe(&args.template, &args.preset, &args.recipe)?;
    apply_common(
        &mut recipe,
        &args.generator,
        args.variant,
        args.seed,
        &args.size,
        &args.palette,
        &args.set,
    )?;
    recipe.animation.enabled = true;
    if recipe.animation.speed <= 0.0 {
        recipe.animation.speed = 1.0;
    }
    recipe.validate()?;

    let (w, h) = (recipe.output.width, recipe.output.height);
    let fps = args.fps.clamp(1, 240);
    let total_frames = (args.duration * fps as f32).round().max(1.0) as u32;

    // аудио: анализ трека
    let mut wav = match &args.audio {
        Some(path) => Some(WavSource::open(path)?),
        None => None,
    };
    let mut analyzer = wav
        .as_ref()
        .map(|w| Analyzer::new(w.sample_rate(), recipe.audio.attack, recipe.audio.release, recipe.audio.auto_gain, recipe.audio.gain));
    if let Some(a) = analyzer.as_mut() {
        a.set_behaviour(
            recipe.audio.attack,
            recipe.audio.release,
            recipe.audio.auto_gain,
            recipe.audio.gain,
        );
        recipe.audio.enabled = true;
    }

    let gpu = Gpu::new_headless()?;
    print_gpu(&gpu);
    let mut renderer = Renderer::new(gpu, w, h)?;

    let out = args
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("{}-animated.mp4", recipe.generator.kind.name())));

    // PNG-кадры или MP4
    let is_mp4 = out.extension().map(|e| e == "mp4").unwrap_or(false);

    if is_mp4 {
        let mut cmd = Process::new("ffmpeg");
        // все входы — до любых опций кодирования
        cmd.args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &fps.to_string(),
            "-i",
            "-",
        ]);
        if args.mux_audio {
            if let Some(a) = &args.audio {
                cmd.arg("-i").arg(a);
            }
        }
        cmd.args(["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p"]);
        if args.mux_audio {
            cmd.args(["-c:a", "aac", "-b:a", "192k", "-shortest"]);
        }
        let mut child = cmd
            .arg(&out)
            .stdin(Stdio::piped())
            .spawn()
            .context(tr("не удалось запустить ffmpeg. Установите ffmpeg или укажите папку для PNG-кадров"))?;

        let mut stdin = child.stdin.take().context(tr("нет stdin у ffmpeg"))?;
        let started = Instant::now();

        for frame in 0..total_frames {
            let t = frame as f32 / fps as f32;
            let audio_state = advance_audio(&mut wav, &mut analyzer, frame, fps, recipe.audio.enabled);
            let pixels = renderer.render_with_audio(&recipe, &audio_state, t)?;
            stdin.write_all(&pixels)?;

            if frame % fps.max(1) == 0 {
                println!(
                    "  кадр {}/{} ({:.0}%)",
                    frame + 1,
                    total_frames,
                    (frame + 1) as f32 / total_frames as f32 * 100.0
                );
            }
        }
        drop(stdin);
        let status = child.wait()?;
        if !status.success() {
            bail!("ffmpeg failed");
        }
        println!(
            "{}",
            trf(
                "Готово: {total_frames} кадров, {:.1} с → {}",
                &[
                    ("total_frames", total_frames.to_string()),
                    ("", format!("{:.1}", started.elapsed().as_secs_f32())),
                    ("", out.display().to_string()),
                ],
            )
        );
    } else {
        std::fs::create_dir_all(&out)?;
        for frame in 0..total_frames {
            let t = frame as f32 / fps as f32;
            let audio_state = advance_audio(&mut wav, &mut analyzer, frame, fps, recipe.audio.enabled);
            let pixels = renderer.render_with_audio(&recipe, &audio_state, t)?;
            let path = out.join(format!("frame-{:05}.png", frame));
            export::save_png(&path, w, h, &pixels)?;
            if frame % fps.max(1) == 0 {
                println!("  {}/{}", frame + 1, total_frames);
            }
        }
        println!(
            "{}",
            trf(
                "Кадры: {} → {}",
                &[("", total_frames.to_string()), ("", out.display().to_string())],
            )
        );
    }
    Ok(())
}

fn advance_audio(
    wav: &mut Option<WavSource>,
    analyzer: &mut Option<Analyzer>,
    frame: u32,
    fps: u32,
    enabled: bool,
) -> wallgen_core::render::AudioState {
    if !enabled {
        return Default::default();
    }
    let (Some(w), Some(a)) = (wav.as_mut(), analyzer.as_mut()) else {
        return Default::default();
    };
    // сколько семплов должно пройти к этому кадру
    let sr = w.sample_rate();
    let target_frames = ((frame + 1) as u64 * sr as u64 / fps as u64) as usize;
    let consumed = ((frame as u64) * sr as u64 / fps as u64) as usize;
    let need = target_frames.saturating_sub(consumed);
    if need > 0 {
        let chunk = w.next_chunk(need);
        if !chunk.is_empty() {
            a.push_interleaved(&chunk, w.channels());
        }
    }
    let s = a.spectrum();
    wallgen_core::render::AudioState {
        bass: s.bass,
        mid: s.mid,
        treble: s.treble,
        level: s.level,
        beat: s.beat,
        beat_phase: s.beat_phase,
        silence: s.silence,
    }
}

fn list() -> Result<()> {
    println!("{}", tr("Генераторы и варианты:"));
    for kind in GeneratorKind::ALL {
        println!(
            "  {:<10} [{}]  {}",
            kind.name(),
            kind.category(),
            kind.description()
        );
        for (i, v) in kind.variants().iter().enumerate() {
            println!("       {i}: {v}");
        }
    }
    println!("\nПалитры:");
    for name in palette::Palette::names() {
        let p = palette::Palette::find(name).unwrap();
        let sw: Vec<String> = p.stops.iter().map(|c| format!("#{:06x}", c)).collect();
        println!("  {:<10} {}", name, sw.join(" "));
    }
    println!("\nПресеты:");
    for (name, _) in recipe::PRESETS {
        println!("  {name}");
    }
    println!("\nШаблонов: {} (wallgen templates)", template::TEMPLATES.len());
    Ok(())
}

fn templates(args: TemplatesArgs) -> Result<()> {
    let mut current = String::new();
    for (slug, name, cat, kind, var, vi) in template::META {
        if let Some(filter) = &args.category {
            if cat != filter {
                continue;
            }
        }
        if *cat != current {
            println!("\n{} [{}]", template::category_title(cat), cat);
            current = cat.to_string();
        }
        println!("  {:<22} {:<28} {}[{}] ({})", slug, name, kind, vi, var);
    }
    println!();
    Ok(())
}

fn show(args: ShowArgs) -> Result<()> {
    let recipe = base_recipe(&args.template, &args.preset, &args.recipe)?;
    print!("{}", recipe.to_toml()?);
    Ok(())
}

fn info() -> Result<()> {
    let gpu = Gpu::new_headless()?;
    print_gpu(&gpu);
    let limits = gpu.adapter.limits();
    println!(
        "{}",
        trf(
            "Максимальный размер текстуры: {}",
            &[("", limits.max_texture_dimension_2d.to_string())],
        )
    );
    println!("\nАудио-устройства (системный захват):");
    let devices = wallgen_audio::LiveCapture::list_devices();
    if devices.is_empty() {
        println!("  (не найдено)");
    }
    for d in devices {
        println!("  {d}");
    }
    println!("\nГенераторов: {}", GeneratorKind::ALL.len());
    println!(
        "{}",
        trf("Шаблонов: {}", &[("", template::TEMPLATES.len().to_string())]),
    );
    Ok(())
}

fn extract_palette(args: ExtractArgs) -> Result<()> {
    let extracted = wallgen_core::extract::extract_from_file(&args.image, args.count)?;
    let hex = extracted.hex();
    println!(
        "{}",
        trf("Палитра из {}:", &[("", args.image.display().to_string())]),
    );
    for (h, (_, share)) in hex.iter().zip(extracted.colors.iter()) {
        let bar = "#".repeat((share * 40.0).round() as usize);
        println!("  {h}  {:>5.1}%  {bar}", share * 100.0);
    }
    let out = if args.toml {
        extracted.to_recipe_toml()
    } else {
        format!(
            "palette = [{}]",
            hex.iter()
                .map(|h| format!("\"{h}\""))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    println!("\n{out}");
    if let Some(path) = &args.out {
        std::fs::write(path, &out)?;
        println!(
            "{}",
            trf("Сохранено в {}", &[("", path.display().to_string())]),
        );
    }
    Ok(())
}

fn audio_info(args: AudioInfoArgs) -> Result<()> {
    let mut wav = WavSource::open(&args.file)?;
    let sr = wav.sample_rate();
    let channels = wav.channels();
    println!(
        "{}: {} Гц, {} кан., {:.1} с",
        args.file.display(),
        sr,
        channels,
        wav.duration_secs()
    );

    let mut analyzer = Analyzer::new(sr, 0.35, 0.12, true, 1.0);
    let step = (sr / args.rate.max(1)) as usize;
    println!("{:>7} {:>6} {:>6} {:>6} {:>6} {:>5}", "t,с", "bass", "mid", "treb", "level", "beat");
    let mut t = 0.0f32;
    loop {
        let chunk = wav.next_chunk(step);
        if chunk.is_empty() {
            break;
        }
        analyzer.push_interleaved(&chunk, channels);
        let s = analyzer.spectrum();
        let bar = |v: f32| "█".repeat((v * 12.0).round() as usize);
        println!(
            "{t:>7.2} {:>6.2} {:>6.2} {:>6.2} {:>6.2} {:>5}",
            s.bass,
            s.mid,
            s.treble,
            s.level,
            if s.beat > 0.5 { "●" } else { "" }
        );
        if t < 0.001 {
            println!("        bass {}", bar(s.bass));
        }
        t += step as f32 / sr as f32;
    }
    Ok(())
}

fn contact_sheet(args: ContactSheetArgs) -> Result<()> {
    let (tw, th) = parse_size(&args.thumb)?;
    let mut list: Vec<template::Template> = template::all()
        .into_iter()
        .filter(|t| args.category.as_deref().map_or(true, |c| t.category == c))
        .collect();
    list.sort_by(|a, b| a.category.cmp(&b.category).then(a.slug.cmp(&b.slug)));

    let gpu = Gpu::new_headless()?;
    let mut renderer = Renderer::new(gpu, tw, th)?;

    let cols = 4usize;
    let rows = list.len().div_ceil(cols);
    let pad = 12u32;
    let label = 18u32;
    let width = cols as u32 * (tw + pad) + pad;
    let height = rows as u32 * (th + label + pad) + pad;
    let mut sheet = vec![0u8; (width * height * 4) as usize];
    // тёмный фон
    for px in sheet.chunks_exact_mut(4) {
        px.copy_from_slice(&[18, 18, 20, 255]);
    }

    println!(
        "{}",
        trf("Рендер {} шаблонов…", &[("", list.len().to_string())]),
    );
    for (i, t) in list.iter().enumerate() {
        let mut preview = t.recipe.clone();
        preview.output.width = tw;
        preview.output.height = th;
        preview.animation.enabled = true;
        let pixels = renderer.render_at(&preview, 0.0)?;

        let cx = pad + (i % cols) as u32 * (tw + pad);
        let cy = pad + (i / cols) as u32 * (th + label + pad);
        for y in 0..th {
            let src = (y * tw * 4) as usize;
            let dst = (((cy + y) * width + cx) * 4) as usize;
            sheet[dst..dst + (tw * 4) as usize]
                .copy_from_slice(&pixels[src..src + (tw * 4) as usize]);
        }
        println!("  [{}/{}] {}", i + 1, list.len(), t.slug);
    }

    if let Some(dir) = args.out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    export::save_png(&args.out, width, height, &sheet)?;
    println!(
        "{}",
        trf("Контактный лист → {}", &[("", args.out.display().to_string())]),
    );
    Ok(())
}

// ---------------------------------------------------------------- помощники

fn print_gpu(gpu: &Gpu) {
    let i = &gpu.info;
    let driver = if i.driver_info.is_empty() {
        tr("драйвер неизвестен")
    } else {
        i.driver_info.as_str()
    };
    println!("GPU: {} [{:?}] — {}", i.name, i.backend, driver);
}

fn parse_size(s: &str) -> Result<(u32, u32)> {
    let (w, h) = s
        .split_once(['x', 'X'])
        .with_context(|| trf("неверный размер `{s}`: ожидался WxH", &[("s", s.to_string())]))?;
    let w = w.trim().parse::<u32>().context(tr("неверная ширина"))?;
    let h = h.trim().parse::<u32>().context(tr("неверная высота"))?;
    Ok((w, h))
}

fn palette_spec(raw: &str) -> Result<recipe::PaletteSpec> {
    if raw.contains('#') {
        let stops: Vec<String> = raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if stops.is_empty() {
            bail!("{}", tr("пустой список цветов"));
        }
        Ok(recipe::PaletteSpec::Stops(stops))
    } else {
        Ok(recipe::PaletteSpec::Name(raw.trim().to_string()))
    }
}

fn seed_mix(base: u32, i: u32) -> u32 {
    let mut x = base.wrapping_add(i.wrapping_mul(0x9e37_79b9));
    x ^= x >> 16;
    x = x.wrapping_mul(0x21f0_aaad);
    x ^= x >> 15;
    x = x.wrapping_mul(0x735a_2d97);
    x ^= x >> 15;
    x
}

#[allow(dead_code)]
fn unused(_: &Path, _: AudioSourceKind) {}
