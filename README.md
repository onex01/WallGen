# wallgen

Генератор абстрактных обоев. Одно ядро на WGSL-шейдерах для CLI, desktop-приложения
(Linux/Windows) и, в перспективе, Android.

![стили](docs/styles.png)

## Что умеет

| Генератор | Стиль | Примеры из `input/` |
|---|---|---|
| `ribbon` | Глянцевые ленты, стеклянные слои | `Monty_*`, `Blue Gradient`, `Фиолетовый фон` |
| `mesh` | Мягкий mesh/aurora-градиент | `Gradient.png`, `Minimalistic Multicolor Gaussian Blur` |
| `marble` | Мрамор, чернила в воде | `ey3jkw`, `pk5e6p`, `wallhaven-q2217l` |
| `neon` | Неоновые линии на чёрном | `wallhaven-jxd5kq`, `Линии.jpg` |
| `celestial` | Планета, кольцо, минимализм | `photo_2026-04-05...`, `wallhaven-yxkzo7` |
| `geometry` | Сетки, дуги, сакральная геометрия | `Patterns.png` |

Пост-обработка: размытие (гаусс), зерно, виньетка, свечение (bloom),
хроматическая аберрация, насыщенность/яркость/сдвиг тона, дизеринг против бандинга.

## Установка

```bash
# Rust (если ещё нет)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# сборка
cargo build --release

# Linux: для GUI нужны заголовки X11/Wayland
sudo apt install libx11-dev libxkbcommon-dev libwayland-dev
```

Бинарники:

- `target/release/wallgen` — консольная утилита
- `target/release/wallgen-gui` — приложение с живым превью

### Windows

Код платформо-независимый: ставится [rustup](https://rustup.rs) с тулчейном
`stable-x86_64-pc-windows-msvc` (нужен Visual Studio Build Tools с C++), затем
`cargo build --release`. Никаких дополнительных библиотек не требуется —
X11/Wayland-зависимости касаются только Linux.

## CLI

```bash
# готовый пресет
wallgen gen --preset flow --size 5120x2880 -o out.png

# быстрый черновик 1280x720
wallgen gen --preset marble --preview

# свои параметры
wallgen gen --generator neon --palette cyber \
            --set post.bloom=0.9 --set generator.bands=11 --seed 5

# своя палитра
wallgen gen --generator mesh --palette "#ff0066,#220044,#00ccff"

# любое поле рецепта точечно
wallgen gen --preset flow --set post.vignette=0.6 --set blur.radius=40

# серия картинок
wallgen batch --preset flow -n 20 --seed-random --size 3840x2160 --out-dir out/

# палитра из вашей картинки
wallgen palette extract input/Monty_6.jpg -c 6 --toml

# прочее
wallgen list        # генераторы, палитры, пресеты
wallgen info        # какой GPU/бэкенд используется
wallgen show --preset aurora   # рецепт в виде TOML
```

## Рецепт

Любая картинка полностью описывается TOML-рецептом — его можно сохранить,
передать другому и получить тот же результат:

```toml
[generator]
kind = "ribbon"   # ribbon|mesh|marble|neon|celestial|geometry
seed = 42
scale = 1.0
warp = 0.55
detail = 5.0
contrast = 1.0
bands = 7.0
gloss = 0.55

[colors]
palette = "monty"   # имя или список hex
reverse = false

[noise]
amount = 0.035
size = 1.0

[blur]
radius = 0.0
iterations = 2

[post]
vignette = 0.35
chromatic = 0.0
bloom = 0.0
brightness = 1.0
saturation = 1.04
hue_shift = 0.0
dither = true

[video]
time = 0.0          # задел под анимацию

[output]
width = 2560
height = 1440
format = "png"
```

## GUI

```bash
./target/release/wallgen-gui     # или ./run-gui.sh
```

Слева — живое превью, справа — слайдеры. Сверху пресеты, справа внизу — вывод.

**Разрешение** задаётся тремя способами:

- быстрые кнопки (1920x1080, 2560x1440, 3840x2160, 5120x2880, 1440x3440, 1080x2400);
- вручную — поля «Ширина»/«Высота» (`16..16384`); можно печатать или тянуть значение мышью;
- кнопка **«Под мой экран»** — подставляет родное разрешение монитора.

Галочка «Держать пропорции» сохраняет соотношение сторон при изменении одной стороны
(например, 2560x1440 → 3840x2160 автоматически). Под полями показан итоговый размер
и число мегапикселей.

Также CLI принимает любое разрешение:

```bash
wallgen gen --preset flow --size 3000x2000 -o out.png
wallgen gen --preset flow --set output.width=1600 --set output.height=1000
```

## Архитектура

```
crates/core   — ядро: рецепт, GPU-контекст, рендер-граф, палитры, экспорт
  src/shaders/common.wgsl   — шум, fbm, палитра, цветовые функции
  src/shaders/blur.wgsl     — разделимое гауссово размытие
  src/shaders/final.wgsl    — грейдинг, bloom, виньетка, зерно, дизеринг
  src/shaders/gen/*.wgsl    — генераторы
crates/cli    — утилита wallgen
crates/app    — приложение wallgen-gui (eframe/egui)
```

Пайплайн: `generator → blur → [bloom] → final → PNG`. Промежуточные текстуры в
`Rgba16Float`, чтобы не терять точность при размытии.

Один и тот же WGSL-код используется везде, поэтому картинка из CLI и из
приложения совпадает.

## Производительность

Замеры release-сборки на CPU-рендерере (llvmpipe, 8 ядер, без дискретного GPU):

| Разрешение | Время |
|---|---|
| 1280x720 | 0.6 с |
| 2560x1440 | 0.6 с |
| 5120x2880 | 1.9 с |

Превью в GUI перерисовывается за ~60 мс. На реальном GPU будет ещё быстрее.

## Планы

- [ ] Анимация (живые обои, видео-экспорт)
- [ ] Android-приложение на том же ядре
- [ ] Больше генераторов и палитр
- [ ] Экспорт JPG/WebP

## Лицензия

MIT
