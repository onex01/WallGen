//! Локализация интерфейса.
//!
//! Русский — исходный язык: строки в коде пишутся по-русски и оборачиваются
//! в [`tr`]. Если язык системы английский, `tr` вернёт перевод из таблицы.
//!
//! Язык выбирается так:
//! 1. переменная `WALLGEN_LANG` (`ru`, `en`);
//! 2. `LC_ALL`, `LC_MESSAGES`, `LANG` — берётся часть до `_` или `.`;
//! 3. иначе русский.

use std::sync::atomic::{AtomicU8, Ordering};

/// Язык интерфейса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    /// Разобрать код языка: `en`, `en_US.UTF-8`, `EN`.
    pub fn parse(raw: &str) -> Option<Self> {
        let base = raw
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match base.as_str() {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// Определить язык по окружению.
    pub fn detect() -> Self {
        if let Ok(value) = std::env::var("WALLGEN_LANG") {
            if let Some(lang) = Lang::parse(&value) {
                return lang;
            }
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(key) {
                if value.trim().is_empty() {
                    continue;
                }
                // C/POSIX — не язык, значит английский по умолчанию
                if let Some(lang) = Lang::parse(&value) {
                    return lang;
                }
                return Lang::En;
            }
        }
        Lang::Ru
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Задать язык на время работы процесса.
pub fn set_lang(lang: Lang) {
    CURRENT.store(
        match lang {
            Lang::Ru => 0,
            Lang::En => 1,
        },
        Ordering::Relaxed,
    );
}

/// Текущий язык.
pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Ru,
    }
}

/// Перевести строку. Русский оригинал — ключ.
///
/// Если перевода нет, возвращается оригинал: интерфейс останется читаемым.
pub fn tr(ru: &'static str) -> &'static str {
    if current() == Lang::Ru {
        return ru;
    }
    match TRANSLATIONS.binary_search_by(|(key, _)| key.cmp(&ru)) {
        Ok(index) => TRANSLATIONS[index].1,
        Err(_) => ru,
    }
}

/// Перевести шаблон и подставить значения.
///
/// Поддерживает именованные `{name}` и позиционные `{}` / `{:.1}` —
/// позиционные подставляются по порядку, поэтому значения нужно заранее
/// привести к строке.
pub fn trf(ru: &'static str, args: &[(&str, String)]) -> String {
    let mut out = tr(ru).to_string();
    for (name, value) in args {
        if name.is_empty() {
            // первый оставшийся плейсхолдер без имени
            if let Some(start) = out.find('{') {
                if let Some(rel_end) = out[start..].find('}') {
                    let end = start + rel_end + 1;
                    out.replace_range(start..end, value);
                }
            }
        } else {
            out = out.replace(&format!("{{{name}}}"), value);
        }
    }
    out
}

/// Пары «русский оригинал → английский перевод», отсортированы по ключу.
static TRANSLATIONS: &[(&str, &str)] = &[
    ("Аберрация", "Chromatic aberration"),
    ("Автогромкость (тихий трек слышно)", "Auto gain (quiet tracks stay visible)"),
    ("Автозапуск включён: {}", "Autostart enabled: {}"),
    ("Автозапуск выключен", "Autostart disabled"),
    ("Автозапуск живых обоев при входе в систему", "Start live wallpaper at login"),
    ("Автозапуск: {e}", "Autostart: {e}"),
    ("Автозапуск: {}", "Autostart: {}"),
    ("Активный режим, FPS", "Active FPS"),
    ("Анимация", "Animation"),
    ("Анимированное видео (MP4) или кадры", "Animated video (MP4) or frames"),
    ("Анимировать генератор", "Animate the generator"),
    ("Бас → скорость", "Bass → speed"),
    ("Быстрый выбор разрешения", "Quick resolution pick"),
    ("Быстрый выбор:", "Quick pick:"),
    ("Вариант:", "Variant:"),
    ("Вернуть стандартные правила", "Restore default rules"),
    ("Виньетка", "Vignette"),
    ("Включить реакцию", "Enable reaction"),
    ("Все", "All"),
    ("Вспышка на бит", "Beat flash"),
    ("Вывод", "Output"),
    ("Высокие → детали", "Treble → detail"),
    ("Высота", "Height"),
    ("Генератор", "Generator"),
    (
        "Генератор абстрактных обоев: статика, анимация, реакция на музыку",
        "Wallpaper generator: stills, animation, music reaction",
    ),
    ("Генераторы и варианты:", "Generators and variants:"),
    ("Глянец", "Gloss"),
    ("Готово", "Ready"),
    ("Готово за {:.2} с → {}", "Done in {:.2} s → {}"),
    ("Готово: {total_frames} кадров, {:.1} с → {}", "Done: {total_frames} frames, {:.1} s → {}"),
    ("Готово: {} шт. за {elapsed:.1} с ({:.2} с/шт.)", "Done: {} items in {elapsed:.1} s ({:.2} s each)"),
    ("Держать пропорции", "Lock aspect ratio"),
    ("Детализация", "Detail"),
    ("Диапазон", "Range"),
    ("Дизеринг (без бандинга)", "Dithering (no banding)"),
    ("Другой", "Random"),
    ("Живые обои", "Live wallpaper"),
    ("Живые обои запущены (pid {pid})", "Live wallpaper started (pid {pid})"),
    ("Живые обои на рабочем столе", "Live wallpaper on the desktop"),
    ("Живые обои остановлены", "Live wallpaper stopped"),
    ("Задать FPS", "Set FPS"),
    ("Запускать при входе в систему", "Start at login"),
    ("Запустить", "Play"),
    ("Запустить обои", "Start wallpaper"),
    ("Захват звука остановлен", "Audio capture stopped"),
    ("Зерно", "Grain"),
    ("Инвертировать палитру", "Invert palette"),
    ("Информация о GPU и доступных аудио-устройствах", "GPU and available audio devices"),
    ("Искажение", "Warp"),
    (
        "Источник — системный звук: подходит любой плеер. Микрофон не используется.",
        "Source is system audio: any player works. The microphone is not used.",
    ),
    ("Итог: {}x{} ({:.2} Мпикс)", "Result: {}x{} ({:.2} MPix)"),
    ("КОД", "CODE"),
    ("Кадры: {} → {}", "Frames: {} → {}"),
    ("Качество превью", "Preview quality"),
    ("Команды", "Commands"),
    ("Контактный лист → {}", "Contact sheet → {}"),
    ("Контраст", "Contrast"),
    ("Максимальный размер текстуры: {}", "Max texture size: {}"),
    ("Масштаб", "Scale"),
    ("На батарее", "On battery"),
    ("Насыщенность", "Saturation"),
    ("Не удалось включить звук: {e}", "Could not start audio: {e}"),
    ("Не удалось запустить: {e}", "Could not start: {e}"),
    ("Не удалось остановить: {e}", "Could not stop: {e}"),
    ("Нет ввода N секунд", "No input for N seconds"),
    ("Нет превью", "No preview"),
    ("Низкое разрешение", "Low resolution"),
    ("Обои уже не запущены", "Wallpaper is not running"),
    ("Окно обоев скрыто", "Wallpaper window hidden"),
    ("Окно перекрыто", "Window occluded"),
    ("Остановить захват", "Stop capture"),
    ("Остановить обои", "Stop wallpaper"),
    ("Открыть графический редактор (по умолчанию)", "Open the graphical editor (default)"),
    ("Ошибка записи: {e}", "Write error: {e}"),
    ("Ошибка рендера: {e}", "Render error: {e}"),
    ("Ошибка сохранения: {e}", "Save error: {e}"),
    ("Ошибка экспорта: {e}", "Export error: {e}"),
    ("Пакетная генерация серии картинок", "Batch-generate a series of images"),
    ("Палитра", "Palette"),
    ("Палитра из {}:", "Palette from {}:"),
    ("Папка", "Folder"),
    ("Пауза", "Pause"),
    ("Перерисовать", "Redraw"),
    ("Под мой экран", "Fit my screen"),
    ("Показать рецепт в виде TOML", "Show the recipe as TOML"),
    ("Правила", "Rules"),
    (
        "Правила применяются по порядку: первое сработавшее задаёт режим.",
        "Rules apply in order: the first matching rule sets the mode.",
    ),
    ("Превью {w}x{h} за {:.0} мс", "Preview {w}x{h} in {:.0} ms"),
    ("Приложение на весь экран", "Fullscreen app"),
    ("Работа с палитрами", "Palette tools"),
    ("Рабочий стол", "Desktop"),
    ("Размер зерна", "Grain size"),
    ("Размытие, px", "Blur, px"),
    ("Разобрать аудиофайл и напечатать реакцию (для отладки)", "Analyse an audio file and print its reaction (debug)"),
    ("Разрешение под экран: {w}x{h}", "Screen resolution: {w}x{h}"),
    ("Реакция на музыку", "Music reaction"),
    ("Рендер {} шаблонов…", "Rendering {} templates…"),
    ("Рендер {}x{}, {}[{}], seed {}…", "Rendering {}x{}, {}[{}], seed {}…"),
    ("Рендер недоступен: нет GPU", "Render unavailable: no GPU"),
    ("Рецепт: {}", "Recipe: {}"),
    ("Сброс времени", "Reset time"),
    ("Свечение", "Bloom"),
    ("Свои цвета", "Custom colors"),
    ("Своё разрешение:", "Custom resolution:"),
    ("Сгенерировать обои (PNG)", "Generate a wallpaper (PNG)"),
    ("Сглаживание (атака)", "Smoothing (attack)"),
    ("Сглаживание (спад)", "Smoothing (release)"),
    ("Сдвиг тона", "Hue shift"),
    ("Сейчас: {} кадров/с", "Now: {} fps"),
    ("Сессия заблокирована", "Session locked"),
    ("Сид", "Seed"),
    ("Скорость", "Speed"),
    ("Слои / плотность", "Layers / density"),
    ("Случайный сид", "Random seed"),
    ("Слушать системный звук", "Listen to system audio"),
    ("Слушаю: {}", "Listening: {}"),
    ("Снижать разрешение при просадке", "Lower resolution when dropping frames"),
    ("Снизить разрешение", "Lower resolution"),
    ("Собрать превью-лист шаблонов (контактный лист)", "Build a template preview sheet"),
    ("Сохранено {w}x{h} за {:.1} с: {}", "Saved {w}x{h} in {:.1} s: {}"),
    ("Сохранено в {}", "Saved to {}"),
    ("Сохранено: {}", "Saved: {}"),
    ("Сохранить PNG", "Save PNG"),
    ("Сохранить рецепт", "Save recipe"),
    ("Список генераторов, палитр, пресетов и шаблонов", "List generators, palettes, presets and templates"),
    ("Список шаблонов", "List templates"),
    ("Статус: запущены (pid {pid})", "Status: running (pid {pid})"),
    ("Статус: не запущены", "Status: not running"),
    ("Текущий рецепт", "Current recipe"),
    ("Тип", "Type"),
    ("Тишина N секунд", "Silence for N seconds"),
    ("Усиление", "Gain"),
    ("Цвет", "Color"),
    ("Целевых кадров/с: {}", "Target FPS: {}"),
    ("Шаблон: {}", "Template: {}"),
    ("Шаблонов: {}", "Templates: {}"),
    ("Шаблоны", "Templates"),
    ("Ширина", "Width"),
    ("Экран выключен", "Screen off"),
    ("Экспорт недоступен: нет GPU", "Export unavailable: no GPU"),
    ("Энергосбережение", "Power saving"),
    ("Энергосбережение, FPS", "Power-save FPS"),
    ("Эффекты", "Effects"),
    ("Язык интерфейса: ru, en (по умолчанию — из локали системы)", "Interface language: ru, en (defaults to the system locale)"),
    ("Яркость", "Brightness"),
    ("автозапуск включён: {}", "autostart enabled: {}"),
    ("автозапуск выключен ({})", "autostart disabled ({})"),
    ("автозапуск: {} ({})", "autostart: {} ({})"),
    ("бас", "bass"),
    ("бит", "beat"),
    ("верх.", "treble"),
    ("включён", "enabled"),
    ("выключен", "disabled"),
    ("драйвер неизвестен", "driver unknown"),
    ("живые обои запущены (pid {pid})", "live wallpaper started (pid {pid})"),
    ("живые обои не были запущены", "live wallpaper was not running"),
    ("живые обои не запущены", "live wallpaper is not running"),
    ("живые обои остановлены", "live wallpaper stopped"),
    ("живые обои уже запущены (pid {pid})", "live wallpaper is already running (pid {pid})"),
    (
        "живые обои уже запущены (pid {pid}); сначала: wallgen live --stop",
        "live wallpaper is already running (pid {pid}); run: wallgen live --stop",
    ),
    ("лог: {}", "log: {}"),
    ("не удалось записать {}", "could not write {}"),
    (
        "не удалось запустить ffmpeg. Установите ffmpeg или укажите папку для PNG-кадров",
        "could not start ffmpeg. Install ffmpeg or pass a directory for PNG frames",
    ),
    ("не удалось открыть окно: {e}", "could not open the window: {e}"),
    ("не удалось прочитать {}", "could not read {}"),
    ("неверная высота", "invalid height"),
    ("неверная ширина", "invalid width"),
    ("неверный размер `{s}`: ожидался WxH", "invalid size `{s}`: expected WxH"),
    ("неизвестный генератор `{name}`; доступны: {}", "unknown generator `{name}`; available: {}"),
    ("неизвестный язык `{code}`: доступны ru, en", "unknown language `{code}`: available ru, en"),
    ("нет GPU: {e}", "no GPU: {e}"),
    ("нет stdin у ffmpeg", "ffmpeg has no stdin"),
    ("общий", "level"),
    ("ошибка рендера: {e}", "render error: {e}"),
    ("пустой список цветов", "empty color list"),
    ("рецепт: {}", "recipe: {}"),
    ("своя", "custom"),
    ("сред.", "mid"),
    ("тишина", "silence"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted() {
        for pair in TRANSLATIONS.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "таблица переводов не отсортирована: {} >= {}",
                pair[0].0,
                pair[1].0
            );
        }
    }

    #[test]
    fn parses_locale_codes() {
        assert_eq!(Lang::parse("en_US.UTF-8"), Some(Lang::En));
        assert_eq!(Lang::parse("ru_RU"), Some(Lang::Ru));
        assert_eq!(Lang::parse("de_DE"), None);
        assert_eq!(Lang::parse("EN"), Some(Lang::En));
    }

    #[test]
    fn missing_translation_falls_back() {
        set_lang(Lang::En);
        assert_eq!(tr("Совершенно новая строка"), "Совершенно новая строка");
        assert_eq!(tr("Готово"), "Ready");
        set_lang(Lang::Ru);
        assert_eq!(tr("Готово"), "Готово");
    }
}
