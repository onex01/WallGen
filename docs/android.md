# Живые обои на Android

## Что это

`wallgen` рисует анимированные абстрактные обои на GPU (wgpu → Vulkan) внутри
стандартного `WallpaperService`. Один и тот же WGSL-код, что и в десктопной
версии, поэтому картинка совпадает с превью в редакторе.

Шаблонов — 56 (14 генераторов × 4 варианта), все лежат в `assets/templates/*.toml`.

## Требования

| Компонент | Версия |
|---|---|
| Android | 7.0+ (API 24) для обоев, **10+ (API 29)** для реакции на музыку |
| Архитектура | `arm64-v8a` (телефоны), `x86_64` (эмулятор) |
| Java | 17+ |
| Rust | stable + таргеты `aarch64-linux-android`, `x86_64-linux-android` |
| Android SDK | platform 35, build-tools 35.0.0, NDK 27.2+ |

## Сборка

Самый простой путь — Makefile, он сам настраивает окружение:

```bash
source ./env.sh     # ANDROID_HOME, NDK, JAVA_HOME, GRADLE_BIN
make doctor         # проверить, всё ли готово
make apk            # нативные .so + APK
make install-apk    # поставить на подключённое устройство

make emulator       # запустить эмулятор (если он нужен)
make dev-stop       # погасить эмулятор и фоновые процессы
```

Эмулятор держит в памяти несколько гигабайт — после проверки его стоит
останавливать: `make dev-stop`.

Если нужно вручную:

```bash
# 1. Таргеты Rust
rustup target add aarch64-linux-android x86_64-linux-android

# 2. Переменные окружения (или один раз: source ./env.sh)
export ANDROID_HOME=$HOME/Android/sdk
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.2.12479018
export JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64

# 3. Нативная библиотека
cargo build --release --target aarch64-linux-android -p wallgen-android
cargo build --release --target x86_64-linux-android -p wallgen-android

# 4. Положить .so в проект
cp target/aarch64-linux-android/release/libwallgen_android.so \
   android/app/src/main/jniLibs/arm64-v8a/
cp target/x86_64-linux-android/release/libwallgen_android.so \
   android/app/src/main/jniLibs/x86_64/

# 5. Каталог шаблонов и иконки
python3 scripts/gen-catalog.py
python3 scripts/gen-icons.py

# 6. APK
cd android
gradle assembleDebug
# → app/build/outputs/apk/debug/app-debug.apk
```

Пути линкеров задаёт `env.sh` через `CARGO_TARGET_<TRIPLE>_LINKER`,
поэтому `.cargo/config.toml` остаётся переносимым.

### Если поменяли шаблоны

Каталог для Android (`assets/index.json`, `assets/templates/`) генерируется
из `templates/*.toml`:

```bash
make catalog
```

### Иконки

Иконки собираются из исходных PNG (`/home/one/Изображения/icon.png`
для Android и `icon-pc.png` для ПК):

```bash
make icons
```

Скрипт создаёт mipmap всех плотностей, adaptive icon (foreground + monochrome
для тематических иконок Android 13+) и `.ico` для Windows.

## Экран настроек

Настройки повторяют десктопный редактор. Вкладка «Настройка» содержит четыре
раздела:

| Раздел | Что настраивается |
|---|---|
| **Вид** | пресеты качества, генератор и вариант, сид, масштаб, искажение, слои, глянец, детализация, контраст, палитра, свои hex-цвета, инверсия, анимация и скорость |
| **Эффекты** | размытие, зерно и его размер, виньетка, свечение, аберрация, насыщенность, яркость, сдвиг тона, дизеринг |
| **Звук** | усиление, сглаживание атаки и спада, бас → скорость, вспышка на бит, высокие → детали, автогромкость |
| **Энергия** | FPS активного и энергосберегающего режима, минимум и максимум, адаптивное разрешение, масштаб рендера, полный редактор правил |

Правила питания задаются списком: условие (на батарее, тишина, экран
выключен, заблокировано, скрыто, простой, полный экран, перекрыто),
действие (пауза, энергосбережение, задать FPS, снизить разрешение) и
параметры (секунды или частота).

### Пресеты качества

| Пресет | Масштаб рендера | FPS активный / экономия | Эффекты |
|---|---|---|---|
| Экономия | 0.5 | 20 / 15 | размытие и свечение выключены |
| Баланс | 0.7 | 30 / 20 | размытие ≤ 24 px |
| Максимум | 1.0 | 60 / 30 | без ограничений |

При первом запуске пресет выбирается по устройству: на слабых телефонах
(`isLowRamDevice` или мало памяти) включается «Экономия», на флагманах —
«Максимум». Любой параметр потом можно поправить вручную.

### Языки

Интерфейс переведён на русский, английский, немецкий и испанский.
Язык берётся из системных настроек Android.

## Установка на телефон

```bash
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

Дальше: открыть **wallgen** → выбрать шаблон → «Живые обои».

## Реакция на музыку

Источник — **системный звук любого плеера** через `AudioPlaybackCapture`,
не микрофон.

1. Включите переключатель «Реакция на музыку».
2. Android покажет системный запрос на захват экрана — разрешите.
3. Включите музыку в любом приложении.

Ограничение системы: приложения с `ALLOW_CAPTURE_BY_NONE` (часть DRM-сервисов)
звук не отдают. Это не ошибка приложения — Android не разрешает захват.

В анализаторе: 4 полосы (бас/середина/верх/общий уровень), детектор бита,
автогромкость. Сглаживание, усиление и автогромкость настраиваются в разделе
«Звук» и сразу передаются анализатору.

## Энергосбережение и нагрев

| Механизм | Что делает |
|---|---|
| `onVisibilityChanged(false)` | цикл отрисовки останавливается |
| Экран выключен | кадры пропускаются, цикл спит |
| `PowerManager.isPowerSaveMode` | переключение на `fps_powersave` |
| Заряд ≤ 20% без зарядки | переключение на `fps_powersave` |
| `power.resolution_scale` | сцена рисуется в меньшем разрешении и растягивается одним проходом |
| `power.adaptive_resolution` | включает масштабирование |
| Правила `[[power.rules]]` | любые условия и действия, как на десктопе |

Частоту кадров считает ядро (`nativeFrameIntervalMs`), а не Kotlin: учитываются
`fps_active`, `fps_powersave`, `fps_min`/`fps_max` и правила `set_fps`.
Время кадра вычитается из интервала, поэтому фактический FPS совпадает с целевым.

Компиляция шейдеров ленивая: собирается только активный генератор, а не все 14.
Это сокращает старт обоев с ~10 секунд до долей секунды на слабых GPU.

Режим экономии памяти (`Rgba8Unorm` вместо `Rgba16Float` для рабочих текстур)
включается автоматически на устройствах с малым объёмом ОЗУ и вдвое снижает
расход видеопамяти.

## Архитектура

```
Kotlin                                    Rust
────────────────────────────────────────  ─────────────────────────
WallgenWallpaperService (WallpaperService)
  └─ GlEngine
       ├─ WallgenNative.nativeCreate(toml, lowMemory) ─► Engine::new (wgpu)
       ├─ nativeAttachSurface(surface)     ─► ANativeWindow_fromSurface
       │                                      └─ Instance::create_surface_unsafe
       ├─ nativeFrameIntervalMs(powersave) ─► Power::fps_*
       ├─ nativeResize(w, h)               ─► surface.configure
       └─ nativeDraw(time)                 ─► render_to_view → present

AudioCaptureService (AudioPlaybackCapture)
  └─ AudioRecord.read() ──► AudioBridge.nativeFeed
                              └─ FFT-анализатор ──► Engine.audio
```

Ключевые файлы:

- `crates/android/src/lib.rs` — JNI-мост, `Engine`, захват звука;
- `android/app/src/main/kotlin/com/wallgen/live/WallgenWallpaperService.kt` — служба обоев;
- `.../AudioCaptureService.kt` — системный звук;
- `.../WallRecipe.kt` — рецепт, пресеты, правила питания, TOML;
- `.../WallStore.kt` — хранение настроек;
- `.../SettingsActivity.kt` — экран настроек.

## Отладка

```bash
adb logcat -s wallgen:* wallgen-audio:*
```

Полезные сообщения: `native handle=`, `attachSurface=`, `frames=`,
`avgDraw=…ms` (среднее время кадра), `powersave=`.

Проверка установленных обоев:

```bash
adb shell dumpsys wallpaper | grep mWallpaperComponent
```

Замер нагрузки:

```bash
adb shell top -b -n 2 -d 5 | grep wallgen
```

## Известные ограничения

- Vulkan обязателен; на очень старых устройствах (API 24–26 с GLES-only) возможен
  пустой экран — там нужен fallback на GLES (пока не реализован).
- Захват звука требует Android 10+ и разрешения MediaProjection.
- Эмулятор рисует медленнее реального устройства (Software Vulkan).
