# WallGen
![banner](docs/banner.png)
Генератор абстрактных обоев: статика, анимация, **живые обои с реакцией на музыку**
для Linux, Windows и Android. Одно WGSL-ядро — одинаковый результат на всех платформах.

![шаблоны](docs/templates.png)

## Что умеет

**56 шаблонов: 14 генераторов × 4 варианта**

| Генератор | Варианты | Стиль |
|---|---|---|
| `ribbon` | silk, glass, wave, fold | глянцевые ленты, стекло |
| `mesh` | aurora, bloom, smoke, dawn | мягкие градиенты, сияние |
| `marble` | ink, marble, oil, nebula | чернила, мрамор, нефть |
| `neon` | contour, tubes, grid, pulse | неоновые линии |
| `celestial` | planet, ring, eclipse, moon | планеты, затмения |
| `geometry` | grid, orbits, sacred, circuit | сетки, сакральная геометрия |
| `nebula` | cosmic, smoke, dust, storm | космос, туманность |
| `liquid` | blobs, gel, drops, metal | капли, метаболы, металл |
| `strands` | fibers, veins, energy, silk | волокна, вены, энергия |
| `contour` | topo, terrain, lines, glow | топографические линии |
| `waves` | ripples, interference, plasma, sea | интерференция, волны |
| `prism` | holo, spectrum, chrome, film | голографик, хром |
| `halftone` | dots, lines, cross, hex | растровые точки |
| `spiral` | galaxy, vortex, shell, whirl | вихри, галактики |

**Пост-обработка:** размытие, зерно, виньетка, свечение (bloom), хроматическая
аберрация, насыщенность, яркость, сдвиг тона, дизеринг против бандинга.

**Реакция на музыку** — системный звук любого плеера (не микрофон):
бас / середина / верх / общий уровень, детектор бита, автогромкость.

**Живые обои** — Android (`WallpaperService`), Windows (`WorkerW`),
Linux (X11 / Wayland layer-shell).

**Энергосбережение** — настраиваемые правила: пауза при полном экране, 30 fps
на батарее, пауза без звука, любой диапазон 1–240 fps.

**Слабые устройства** — пресеты «Экономия / Баланс / Максимум», масштаб рендера
с однопроходным апскейлом, адаптивное разрешение (масштаб сам снижается, если
кадр не укладывается в бюджет), ленивая компиляция шейдеров, кэш bind groups,
выбор backend'а GL/Vulkan. На Redmi 9A (PowerVR GE8320) пресет «Экономия»
даёт ~20 fps при 34 % одного ядра и температуре 40 °C.

**Локализация** — русский, английский, немецкий, испанский: интерфейс Android,
редактор и консоль. `--lang ru|en`, автоподхват локали системы, названия
шаблонов тоже переводятся.

## Установка

### Одной командой

```bash
./scripts/install-deps.sh
```

Скрипт сам определяет пакетный менеджер (**apt, dnf/yum, pacman, zypper, apk**)
и ставит: компилятор, библиотеки X11/Wayland, JDK 21, mingw для Windows,
ffmpeg, Rust с нужными таргетами, Android SDK + NDK, Gradle.

```bash
./scripts/install-deps.sh --dry-run   # показать план
./scripts/install-deps.sh --minimal   # без Android
make install-deps                     # то же через make
```

Уже установленное пропускается, отсутствующие в репозитории пакеты
не ломают установку — скрипт сообщает о них и продолжает.

Подробности по дистрибутивам: [docs/build.md](docs/build.md).

### Сборка через Makefile

```bash
make                 # справка по всем целям
source ./env.sh      # настроить окружение (ANDROID_HOME, JAVA_HOME, NDK…)
make doctor          # проверить инструменты и таргеты
make setup           # доставить Rust-таргеты и каталог шаблонов
```

| Цель | Что делает |
|---|---|
| `make build` | debug-сборка Linux |
| `make release` | релизные бинарники Linux |
| `make windows` | `.exe` для Windows |
| `make apk` | APK (сразу собирает нативные `.so`) |
| `make all` | Linux + Windows + APK |
| `make dist` | сложить готовые файлы в `dist/` |
| `make test` | тесты |
| `make install-apk` | поставить APK на устройство |
| `make emulator` | запустить эмулятор Android |
| `make emulator-stop` | остановить эмулятор |
| `make dev-stop` | остановить эмулятор, adb, Xvfb, wallgen |
| `make status` | размер кэшей и артефактов |
| `make clean` | убрать артефакты (исходники не трогает) |
| `make distclean` | убрать и генерируемое (восстановит `make setup`) |

Окружение подхватывается автоматически; переопределить можно на лету:

```bash
make apk ANDROID_HOME=/opt/android-sdk
make apk ANDROID_NDK_VERSION=26.1.10909125
```

**Важно:** эмулятор Android занимает несколько гигабайт памяти.
После работы его нужно гасить:

```bash
make dev-stop
```

Если в системе нет JDK, Android-сборка просто пропускается, а Linux и Windows
собираются как обычно. Поставить JDK: `sudo apt install openjdk-21-jdk`.

### Без Makefile

```bash
cargo build --release
# Windows
cargo build --release --target x86_64-pc-windows-gnu -p wallgen-cli
```

Один исполняемый файл:

| Команда | Назначение |
|---|---|
| `wallgen` | графический редактор с живым превью |
| `wallgen gui` | то же явно |
| `wallgen live` | живые обои (отдельный процесс) |
| `wallgen gen`, `batch`, `video` | консольная генерация |
| `wallgen autostart enable` | запускать обои при входе в систему |
| `wallgen --lang en …` | язык интерфейса для любой команды |

## Быстрый старт

```bash
wallgen templates                       # список шаблонов
wallgen gen --template ribbon-silk --size 3840x2160 -o out.png
wallgen batch --template marble-ink -n 20 --seed-random --out-dir out/
wallgen video --template neon-contour --duration 10 --fps 60 \
              --audio track.wav --mux-audio -o out.mp4
wallgen palette extract photo.jpg -c 6 --toml
wallgen live                    # живые обои (в фоне)
wallgen live --foreground       # в текущем терминале
wallgen live --stop             # остановить
```

`wallgen gen` понимает любое разрешение:

```bash
wallgen gen --template flow --size 3000x2000 -o out.png
wallgen gen --template flow --set output.width=1600 --set output.height=1000
```

## GUI

```bash
wallgen          # или wallgen gui
```

![редактор](docs/editor.png)

Четыре вкладки:

1. **Генератор** — тип, вариант, параметры, палитра, эффекты, разрешение.
2. **Шаблоны** — галерея из 56 миниатюр с фильтром по категории.
3. **Живые обои** — анимация, индикаторы спектра, запуск/остановка обоев,
   автозапуск при входе в систему.
4. **Энергосбережение** — FPS и таблица правил.

## Платформы

### Linux и Windows

```bash
wallgen live                                            # Linux
wallgen.exe live                                        # Windows
```

`wallgen live` запускает обои отдельным процессом и возвращает управление.
Лог — `<конфиг>/live.log`, PID — `<конфиг>/live.pid`.
Изменения рецепта подхватываются на лету: сохраните настройки в редакторе,
и обои перезагрузят рецепт без перезапуска.

| Платформа | Как | Статус |
|---|---|---|
| Linux X11 | `_NET_WM_WINDOW_TYPE_DESKTOP` + `BELOW` | KDE, Xfce, MATE, Cinnamon, i3 |
| Linux Wayland | layer-shell `background` | KDE Plasma, Sway, Hyprland, river, labwc |
| GNOME | — | не поддерживается (ограничение оболочки) |
| Windows 10/11 | окно в `WorkerW` за иконками | работает, переустановка при рестарте Explorer |

Подробности: [docs/live-wallpapers.md](docs/live-wallpapers.md).

### Android

```bash
make apk             # соберёт .so и APK
make install-apk     # установит на подключённое устройство
```

Открыть приложение → выбрать шаблон → «Живые обои». В разделе «Настройка»
четыре вкладки: Вид, Эффекты, Звук, Энергия — те же параметры, что на ПК,
адаптированные под сенсорный экран.

Подробности, включая захват звука и ограничения:
[docs/android.md](docs/android.md).

## Рецепт

Всё описывается TOML — одинаково для CLI, GUI, Android и хостов:

```toml
[generator]
kind = "ribbon"
variant = 1          # glass
seed = 42
scale = 1.0
warp = 0.55
detail = 5.0
bands = 7.0
gloss = 0.55

[colors]
palette = "monty"    # имя или ["#ff0066", "#220044"]
reverse = false

[animation]
enabled = true
speed = 1.0

[audio]
enabled = true
source = "system"    # system | mic | file | off
bass_speed = 0.35    # бас ускоряет движение
beat_flash = 0.55    # вспышка на бит
treble_detail = 0.30 # высокие добавляют деталей

[power]
fps_active = 60
fps_powersave = 30
fps_min = 10
fps_max = 120

[[power.rules]]
when = "fullscreen_app"
action = "pause"

[[power.rules]]
when = "on_battery"
action = "throttle"

[output]
width = 2560
height = 1440
```

Условия правил: `fullscreen_app`, `on_battery`, `screen_off`, `locked`,
`hidden`, `idle`, `silence`, `occluded`.
Действия: `pause`, `throttle`, `set_fps(N)`, `reduce_resolution`.

## Архитектура

```
crates/core      ядро: рецепт, GPU, рендер-граф, палитры, шаблоны
  shaders/common.wgsl     шум, fbm, палитра, помощники
  shaders/gen/*.wgsl      14 генераторов (по 4 варианта в каждом)
  shaders/blur.wgsl       разделимое гауссово размытие
  shaders/final.wgsl      грейдинг, bloom, виньетка, зерно, дизеринг
crates/audio     FFT-анализатор, системный захват звука
crates/cli       единый бинарник wallgen (GUI, CLI, живые обои)
crates/app       редактор (eframe/egui), библиотека wallgen_app
crates/live      хосты живых обоев (X11, Wayland layer-shell, Windows), автозапуск, PID
crates/android   JNI-мост + wgpu для WallpaperService
```

Пайплайн: `генератор → blur → [bloom] → final → экран или PNG`.
Промежуточные текстуры в `Rgba16Float`, чтобы не терять точность при размытии.

## Производительность

Release, CPU-рендерер (llvmpipe, 8 ядер, без дискретного GPU):

| Разрешение | Время |
|---|---|
| 1280x720 | 0.6 с |
| 2560x1440 | 0.6 с |
| 5120x2880 | 1.9 с |

Превью в GUI — около 60 мс на кадр. На реальном GPU в разы быстрее.

## Тесты

```bash
cargo test
```

Тесты: рецепты и пресеты, палитры, валидация, 56 шаблонов, покрытие вариантов,
правила питания, FFT-анализатор (полосы, бит, тишина), таблица переводов.

## Лицензия

MIT
