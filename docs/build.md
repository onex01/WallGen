# Сборка на разных дистрибутивах

`wallgen` собирается на любом Linux с Rust. Ниже — что поставить вручную
или одной командой.

## Автоматически

```bash
./scripts/install-deps.sh            # всё: пакеты, Rust, JDK, Android SDK, Gradle
./scripts/install-deps.sh --dry-run  # только показать план
./scripts/install-deps.sh --minimal  # без Android (Linux + Windows)
```

Скрипт сам определяет пакетный менеджер и раскладывает имена пакетов:

| Что | apt (Debian/Ubuntu) | dnf (Fedora/RHEL) | pacman (Arch) | zypper (openSUSE) |
|---|---|---|---|---|
| Компилятор | `build-essential` | `gcc gcc-c++ make` | `base-devel` | `gcc gcc-c++ make` |
| pkg-config | `pkg-config` | `pkgconf-pkg-config` | `pkgconf` | `pkg-config` |
| X11 / Wayland | `libx11-dev libxkbcommon-dev libwayland-dev` | `libX11-devel libxkbcommon-devel wayland-devel` | `libx11 libxkbcommon wayland` | `libX11-devel libxkbcommon-devel wayland-devel` |
| JDK 21 | `openjdk-21-jdk` | `java-21-openjdk-devel` | `jdk21-openjdk` | `java-21-openjdk-devel` |
| mingw (Windows) | `gcc-mingw-w64-x86-64` | `mingw64-gcc` | `mingw-w64-gcc` | `mingw64-cross-gcc` |
| Видео | `ffmpeg` | `ffmpeg-free` | `ffmpeg` | `ffmpeg` |
| Захват звука | `pulseaudio-utils` | `pulseaudio-utils` | `pulseaudio` | `pulseaudio-utils` |

Если пакета нет в репозитории, скрипт сообщает об этом и продолжает —
остальное ставится.

## Вручную

### Debian / Ubuntu

```bash
sudo apt update
sudo apt install build-essential pkg-config git curl unzip \
  libx11-dev libxkbcommon-dev libwayland-dev libxkbcommon-x11-dev \
  openjdk-21-jdk gcc-mingw-w64-x86-64 ffmpeg pulseaudio-utils
```

### Fedora / RHEL

```bash
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config git curl unzip \
  libX11-devel libxkbcommon-devel wayland-devel \
  java-21-openjdk-devel mingw64-gcc ffmpeg-free pulseaudio-utils
```

`ffmpeg` (полный) есть в RPM Fusion:

```bash
sudo dnf install https://download1.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm
sudo dnf install ffmpeg
```

### Arch / Manjaro

```bash
sudo pacman -S --needed base-devel pkgconf git curl unzip \
  libx11 libxkbcommon wayland \
  jdk21-openjdk mingw-w64-gcc ffmpeg
```

`parec` для захвата музыки: в Arch он в пакете `pulseaudio`, но если
используется PipeWire, ставить `pulseaudio` не нужно — `pw-record`
поддерживается как альтернатива. Для `parec` с PipeWire:

```bash
sudo pacman -S pipewire-pulse   # обычно уже стоит
```

### openSUSE

```bash
sudo zypper install gcc gcc-c++ make pkg-config git curl unzip \
  libX11-devel libxkbcommon-devel wayland-devel \
  java-21-openjdk-devel mingw64-cross-gcc ffmpeg pulseaudio-utils
```

### Alpine

```bash
sudo apk add build-base pkgconf git curl unzip \
  libx11-dev libxkbcommon-dev wayland-dev \
  openjdk21 mingw-w64-gcc ffmpeg
```

Alpine использует musl — часть зависимостей может потребовать
`gcompat`. Для сборки APK удобнее Debian/Fedora/Arch.

## Android SDK и Gradle

Ставятся автоматически скриптом в:

- SDK — `~/Android/sdk`
- Gradle — `~/.local/share/wallgen/gradle`

Другие пути подхватываются, если задать `ANDROID_HOME` / `GRADLE_BIN`.
Проверка: `make env`.

## Проверка

```bash
make doctor
```

Показывает, что найдено и чего не хватает:

```
✓ cargo            cargo 1.100.0
✓ JAVA_HOME        /usr/lib/jvm/java-21-openjdk-amd64
✓ ANDROID_HOME     /home/user/Android/sdk
✓ NDK              /home/user/Android/sdk/ndk/27.2.12479018
✓ gradle           /home/user/.local/share/wallgen/gradle/gradle-8.13/bin/gradle
✓ mingw            Windows-сборка доступна
```

## Минимальная сборка без Android

Если нужны только Linux и Windows:

```bash
./scripts/install-deps.sh --minimal
make release windows
```

## Проблемы с NDK

### `linker .../aarch64-linux-android24-clang not found`

В новых NDK (30 и выше) нет линкеров под старые API. `env.sh` сам выбирает
самый низкий доступный API, а `make apk` подставляет его в `minSdk`:

```
  NDK: /home/user/Android/sdk/ndk/30.0.16248370
  линкер: aarch64-linux-android26-clang (API 26)
  minSdk: 26
```

Если нужен именно API 24 (Android 7.0), поставьте NDK 27:

```bash
sdkmanager --install "ndk;27.2.12479018"
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.2.12479018
make apk
```

### `NDK непригоден: ... нет toolchains/llvm/prebuilt`

NDK скачался неполностью или удалён наполовину:

```bash
sdkmanager --uninstall "ndk;30.0.16248370"
sdkmanager --install  "ndk;30.0.16248370"
```

Проверка: `make env` — строка `NDK` должна быть с галочкой.

### Какой NDK используется

`env.sh` берёт `ANDROID_NDK_HOME`, если задан, иначе самую свежую версию
из `$ANDROID_HOME/ndk`. Посмотреть: `make env`.

### Проверить minSdk в готовом APK

```bash
aapt2 dump badging android/app/build/outputs/apk/debug/app-debug.apk | grep minSdk
```
