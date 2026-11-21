#!/usr/bin/env bash
# Полная установка окружения для сборки wallgen.
#
#   ./scripts/install-deps.sh              установить всё
#   ./scripts/install-deps.sh --dry-run    только показать, что будет сделано
#   ./scripts/install-deps.sh --minimal    без Android (Linux + Windows)
#   ./scripts/install-deps.sh --with-emulator  плюс эмулятор Android
#
# Поддерживаются: apt (Debian/Ubuntu), dnf/yum (Fedora/RHEL),
# pacman (Arch/Manjaro), zypper (openSUSE), apk (Alpine).
#
# Скрипт идемпотентен: уже установленное пропускается.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Подхватываем уже установленное (JDK, Gradle, SDK) и PATH к cargo
if [ -d "$HOME/.cargo/bin" ]; then
  case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) export PATH="$HOME/.cargo/bin:$PATH" ;;
  esac
fi
WALLGEN_ENV_QUIET=1
# shellcheck disable=SC1091
. "$ROOT/env.sh"
unset WALLGEN_ENV_QUIET

DRY_RUN=0
MINIMAL=0
WITH_EMULATOR="${WALLGEN_WITH_EMULATOR:-0}"

ANDROID_SDK_DIR="${ANDROID_SDK_DIR:-${ANDROID_HOME:-$HOME/Android/sdk}}"
ANDROID_NDK_VERSION="${ANDROID_NDK_VERSION:-27.2.12479018}"
ANDROID_PLATFORM="${ANDROID_PLATFORM:-35}"
BUILD_TOOLS_VERSION="${BUILD_TOOLS_VERSION:-35.0.0}"
GRADLE_VERSION="${GRADLE_VERSION:-8.13}"
GRADLE_DIR="${GRADLE_DIR:-$HOME/.local/share/wallgen/gradle}"
CMDLINE_TOOLS_URL="${CMDLINE_TOOLS_URL:-https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip}"

# ---------------------------------------------------------------- вывод
if [ -t 1 ]; then
  C_RESET=$'\033[0m'; C_BOLD=$'\033[1m'; C_DIM=$'\033[2m'
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BLUE=$'\033[36m'
else
  C_RESET=""; C_BOLD=""; C_DIM=""; C_GREEN=""; C_YELLOW=""; C_RED=""; C_BLUE=""
fi

step()  { printf '\n%s==> %s%s\n' "$C_BLUE" "$1" "$C_RESET"; }
ok()    { printf '  %s✓%s %s\n' "$C_GREEN" "$C_RESET" "$1"; }
skip()  { printf '  %s·%s %s\n' "$C_DIM" "$C_RESET" "$1"; }
warn()  { printf '  %s!%s %s\n' "$C_YELLOW" "$C_RESET" "$1"; }
fail()  { printf '  %s✗%s %s\n' "$C_RED" "$C_RESET" "$1"; }
die()   { fail "$1"; exit 1; }

run() {
  if [ "$DRY_RUN" = "1" ]; then
    printf '  %s$ %s%s\n' "$C_DIM" "$*" "$C_RESET"
    return 0
  fi
  "$@"
}

# ---------------------------------------------------------------- аргументы
for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --minimal) MINIMAL=1 ;;
    --with-emulator) WITH_EMULATOR=1 ;;
    -h|--help)
      sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) die "неизвестный аргумент: $arg" ;;
  esac
done

# ---------------------------------------------------------------- пакетный менеджер
PM=""
for candidate in apt-get dnf yum pacman zypper apk; do
  if command -v "$candidate" >/dev/null 2>&1; then
    PM="$candidate"
    break
  fi
done
[ -n "$PM" ] || die "не найден пакетный менеджер (apt/dnf/pacman/zypper/apk)"

# sudo нужен только не-root
SUDO=""
if [ "$(id -u)" -ne 0 ]; then
  if command -v sudo >/dev/null 2>&1; then
    SUDO="sudo"
  else
    die "нужны права root: запустите от root или установите sudo"
  fi
fi

DISTRO="$(. /etc/os-release 2>/dev/null && printf '%s' "${PRETTY_NAME:-unknown}")"
printf '%s\n' "${C_BOLD}wallgen: установка окружения${C_RESET}"
printf '  система: %s\n' "$DISTRO"
printf '  менеджер: %s\n' "$PM"
[ "$DRY_RUN" = "1" ] && printf '  %sрежим: только показать команды%s\n' "$C_YELLOW" "$C_RESET"

# ---------------------------------------------------------------- списки пакетов
# Общие (по именам в каждом дистрибутиве)
case "$PM" in
  apt-get)
    PKGS_BASE=(build-essential pkg-config git curl unzip ca-certificates)
    PKGS_GUI=(libx11-dev libxkbcommon-dev libwayland-dev libxkbcommon-x11-dev)
    PKGS_JAVA=(openjdk-21-jdk)
    PKGS_JAVA_ALT=(openjdk-17-jdk)
    PKGS_MINGW=(gcc-mingw-w64-x86-64)
    PKGS_MEDIA=(ffmpeg)
    PKGS_AUDIO=(pulseaudio-utils)
    PKGS_EMU=(qemu-kvm)
    ;;
  dnf|yum)
    PKGS_BASE=(gcc gcc-c++ make pkgconf-pkg-config git curl unzip ca-certificates)
    PKGS_GUI=(libX11-devel libxkbcommon-devel wayland-devel)
    PKGS_JAVA=(java-21-openjdk-devel)
    PKGS_JAVA_ALT=(java-17-openjdk-devel)
    PKGS_MINGW=(mingw64-gcc)
    PKGS_MEDIA=(ffmpeg-free)
    PKGS_AUDIO=(pulseaudio-utils)
    PKGS_EMU=(qemu-kvm)
    ;;
  pacman)
    PKGS_BASE=(base-devel pkgconf git curl unzip ca-certificates)
    PKGS_GUI=(libx11 libxkbcommon wayland)
    PKGS_JAVA=(jdk21-openjdk)
    PKGS_JAVA_ALT=(jdk17-openjdk)
    PKGS_MINGW=(mingw-w64-gcc)
    PKGS_MEDIA=(ffmpeg)
    PKGS_AUDIO=(pulseaudio)
    PKGS_EMU=(qemu-full)
    ;;
  zypper)
    PKGS_BASE=(gcc gcc-c++ make pkg-config git curl unzip ca-certificates)
    PKGS_GUI=(libX11-devel libxkbcommon-devel wayland-devel)
    PKGS_JAVA=(java-21-openjdk-devel)
    PKGS_JAVA_ALT=(java-17-openjdk-devel)
    PKGS_MINGW=(mingw64-cross-gcc)
    PKGS_MEDIA=(ffmpeg)
    PKGS_AUDIO=(pulseaudio-utils)
    PKGS_EMU=(qemu-kvm)
    ;;
  apk)
    PKGS_BASE=(build-base pkgconf git curl unzip ca-certificates)
    PKGS_GUI=(libx11-dev libxkbcommon-dev wayland-dev)
    PKGS_JAVA=(openjdk21)
    PKGS_JAVA_ALT=(openjdk17)
    PKGS_MINGW=(mingw-w64-gcc)
    PKGS_MEDIA=(ffmpeg)
    PKGS_AUDIO=(pulseaudio-utils)
    PKGS_EMU=()
    ;;
esac

pkg_installed() {
  local pkg="$1"
  case "$PM" in
    apt-get) dpkg -s "$pkg" >/dev/null 2>&1 ;;
    dnf|yum) rpm -q "$pkg" >/dev/null 2>&1 ;;
    pacman) pacman -Qq "$pkg" >/dev/null 2>&1 ;;
    zypper) rpm -q "$pkg" >/dev/null 2>&1 ;;
    apk) apk info -e "$pkg" >/dev/null 2>&1 ;;
    *) return 1 ;;
  esac
}

pm_refresh() {
  case "$PM" in
    apt-get) run $SUDO apt-get update -qq ;;
    dnf) run $SUDO dnf makecache -q ;;
    yum) run $SUDO yum makecache -q ;;
    pacman) run $SUDO pacman -Sy --noconfirm >/dev/null ;;
    zypper) run $SUDO zypper --non-interactive refresh ;;
    apk) run $SUDO apk update ;;
  esac
}

pm_install() {
  case "$PM" in
    apt-get) run env DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y --no-install-recommends "$@" ;;
    dnf) run $SUDO dnf install -y "$@" ;;
    yum) run $SUDO yum install -y "$@" ;;
    pacman) run $SUDO pacman -S --needed --noconfirm "$@" ;;
    zypper) run $SUDO zypper --non-interactive install --no-recommends "$@" ;;
    apk) run $SUDO apk add --no-cache "$@" ;;
  esac
}

# Ставим группу: сначала целиком, при неудаче — по одному, чтобы одна
# отсутствующая в репозитории пакета не ломала остальные.
install_group() {
  local title="$1"; shift
  local -a wanted=()
  local pkg

  for pkg in "$@"; do
    if pkg_installed "$pkg"; then
      skip "$pkg (уже установлен)"
    else
      wanted+=("$pkg")
    fi
  done

  [ "${#wanted[@]}" -eq 0 ] && return 0

  if [ "$DRY_RUN" = "1" ]; then
    printf '  %s$ установить: %s%s\n' "$C_DIM" "${wanted[*]}" "$C_RESET"
    return 0
  fi

  if pm_install "${wanted[@]}" >/dev/null 2>&1; then
    for pkg in "${wanted[@]}"; do ok "$pkg"; done
    return 0
  fi

  # по одному
  local failed=()
  for pkg in "${wanted[@]}"; do
    if pm_install "$pkg" >/dev/null 2>&1; then
      ok "$pkg"
    else
      failed+=("$pkg")
    fi
  done
  if [ "${#failed[@]}" -gt 0 ]; then
    warn "$title: не удалось поставить ${failed[*]}"
    return 1
  fi
}

# ---------------------------------------------------------------- Rust
install_rust() {
  step "Rust"
  if command -v cargo >/dev/null 2>&1; then
    ok "cargo $(cargo -V 2>/dev/null | awk '{print $2}')"
  else
    warn "cargo не найден — устанавливаю rustup"
    if [ "$DRY_RUN" = "1" ]; then
      printf '  %s$ curl https://sh.rustup.rs | sh -s -- -y --profile minimal%s\n' "$C_DIM" "$C_RESET"
    else
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --no-modify-path >/dev/null
      ok "rustup установлен"
    fi
  fi

  if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
  fi
  export PATH="$HOME/.cargo/bin:$PATH"

  if command -v rustup >/dev/null 2>&1; then
    local targets=(x86_64-unknown-linux-gnu x86_64-pc-windows-gnu)
    [ "$MINIMAL" = "0" ] && targets+=(aarch64-linux-android x86_64-linux-android)
    for t in "${targets[@]}"; do
      if rustup target list --installed 2>/dev/null | grep -qx "$t"; then
        skip "target $t"
      else
        run rustup target add "$t" >/dev/null && ok "target $t"
      fi
    done
  fi
}

# ---------------------------------------------------------------- Java
install_java() {
  step "Java (нужна для APK)"
  if [ -n "${JAVA_HOME:-}" ] && [ -x "$JAVA_HOME/bin/java" ]; then
    ok "JDK: $JAVA_HOME"
    return 0
  fi
  if command -v java >/dev/null 2>&1; then
    ok "java: $(command -v java)"
    return 0
  fi

  if install_group "JDK" "${PKGS_JAVA[@]}"; then
    :
  else
    warn "пробую запасной вариант JDK"
    install_group "JDK (альтернатива)" "${PKGS_JAVA_ALT[@]}" || true
  fi

  if [ "$DRY_RUN" = "0" ]; then
    # shellcheck disable=SC1091
    ( source "$ROOT/env.sh" >/dev/null 2>&1 || true
      if [ -n "${JAVA_HOME:-}" ]; then ok "JDK: $JAVA_HOME"; else warn "JDK не найден в стандартных путях"; fi )
  fi
}

# ---------------------------------------------------------------- Android SDK
install_android() {
  step "Android SDK и NDK"

  if [ -x "$ANDROID_SDK_DIR/cmdline-tools/latest/bin/sdkmanager" ]; then
    ok "cmdline-tools уже есть: $ANDROID_SDK_DIR"
  else
    if [ "$DRY_RUN" = "1" ]; then
      printf '  %s$ скачать cmdline-tools в %s%s\n' "$C_DIM" "$ANDROID_SDK_DIR" "$C_RESET"
    else
      mkdir -p "$ANDROID_SDK_DIR"
      local tmp
      tmp="$(mktemp -d)"
      curl -sSL -o "$tmp/cmdline-tools.zip" "$CMDLINE_TOOLS_URL" \
        || die "не удалось скачать cmdline-tools"
      python3 - "$tmp/cmdline-tools.zip" "$tmp" <<'PY'
import sys, zipfile
zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])
PY
      mkdir -p "$ANDROID_SDK_DIR/cmdline-tools"
      rm -rf "$ANDROID_SDK_DIR/cmdline-tools/latest"
      mv "$tmp/cmdline-tools" "$ANDROID_SDK_DIR/cmdline-tools/latest"
      rm -rf "$tmp"
      ok "cmdline-tools распакованы"
    fi
  fi

  export ANDROID_HOME="$ANDROID_SDK_DIR"
  export ANDROID_SDK_ROOT="$ANDROID_SDK_DIR"
  export PATH="$ANDROID_SDK_DIR/cmdline-tools/latest/bin:$ANDROID_SDK_DIR/platform-tools:$PATH"

  if [ "$DRY_RUN" = "1" ]; then
    printf '  %s$ sdkmanager --licenses; sdkmanager "platform-tools" "platforms;android-%s" "build-tools;%s" "ndk;%s"%s\n' \
      "$C_DIM" "$ANDROID_PLATFORM" "$BUILD_TOOLS_VERSION" "$ANDROID_NDK_VERSION" "$C_RESET"
    return 0
  fi

  # Java нужен sdkmanager
  if ! command -v java >/dev/null 2>&1; then
    warn "без Java sdkmanager не запустится — пропускаю Android"
    return 1
  fi

  yes | sdkmanager --licenses >/dev/null 2>&1 || true

  local -a packages=(
    "platform-tools"
    "platforms;android-$ANDROID_PLATFORM"
    "build-tools;$BUILD_TOOLS_VERSION"
    "ndk;$ANDROID_NDK_VERSION"
  )
  if [ "$WITH_EMULATOR" = "1" ]; then
    packages+=("emulator" "system-images;android-$ANDROID_PLATFORM;google_apis;x86_64")
  fi

  if [ -n "${ANDROID_NDK_HOME:-}" ] && [ -d "$ANDROID_NDK_HOME" ]; then
    ok "NDK уже есть: $ANDROID_NDK_HOME"
  fi

  local pkg
  for pkg in "${packages[@]}"; do
    if sdkmanager --list_installed 2>/dev/null | grep -q "^ *$pkg "; then
      skip "$pkg"
    else
      if sdkmanager "$pkg" >/dev/null 2>&1; then
        ok "$pkg"
      else
        warn "$pkg — не удалось установить"
      fi
    fi
  done
}

# ---------------------------------------------------------------- Gradle
install_gradle() {
  step "Gradle"
  if [ -n "${GRADLE_BIN:-}" ] && [ -x "$GRADLE_BIN" ]; then
    ok "gradle: $GRADLE_BIN"
    return 0
  fi
  if command -v gradle >/dev/null 2>&1; then
    ok "gradle $(gradle -v 2>/dev/null | awk '/^Gradle/{print $2}')"
    return 0
  fi

  local existing
  existing="$(ls -1d "$GRADLE_DIR"/gradle-*/bin/gradle 2>/dev/null | head -1 || true)"
  if [ -n "$existing" ]; then
    ok "gradle: $existing"
    return 0
  fi

  if [ "$DRY_RUN" = "1" ]; then
    printf '  %s$ скачать gradle-%s в %s%s\n' "$C_DIM" "$GRADLE_VERSION" "$GRADLE_DIR" "$C_RESET"
    return 0
  fi

  mkdir -p "$GRADLE_DIR"
  local tmp
  tmp="$(mktemp -d)"
  if curl -sSL -o "$tmp/gradle.zip" \
      "https://services.gradle.org/distributions/gradle-${GRADLE_VERSION}-bin.zip"; then
    python3 - "$tmp/gradle.zip" "$GRADLE_DIR" <<'PY'
import sys, zipfile
zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])
PY
    rm -rf "$tmp"
    ok "gradle $GRADLE_VERSION → $GRADLE_DIR"
  else
    rm -rf "$tmp"
    warn "не удалось скачать Gradle (Android-сборка будет недоступна)"
  fi
}

# ---------------------------------------------------------------- main
pm_refresh

step "Базовые инструменты"
install_group "базовые" "${PKGS_BASE[@]}" || true

step "Библиотеки для окна (X11 / Wayland)"
install_group "графические" "${PKGS_GUI[@]}" || true

step "Кросс-компиляция под Windows"
install_group "mingw" "${PKGS_MINGW[@]}" || true

step "Медиа и звук (видео-экспорт, захват музыки)"
install_group "ffmpeg" "${PKGS_MEDIA[@]}" || true
install_group "аудио" "${PKGS_AUDIO[@]}" || true

install_rust

if [ "$MINIMAL" = "0" ]; then
  install_java
  install_android || warn "Android SDK не установлен"
  install_gradle
else
  step "Android"
  skip "пропущено (--minimal)"
fi

if [ "$WITH_EMULATOR" = "1" ] && [ "${#PKGS_EMU[@]}" -gt 0 ]; then
  step "Эмулятор (KVM)"
  install_group "виртуализация" "${PKGS_EMU[@]}" || true
fi

# ---------------------------------------------------------------- итог
step "Проверка"
if [ "$DRY_RUN" = "1" ]; then
  printf '  %sэто был предпросмотр; запустите без --dry-run%s\n' "$C_YELLOW" "$C_RESET"
else
  # shellcheck disable=SC1091
  ( set +u; . "$ROOT/env.sh" ) || true
  printf '\n%sГотово.%s Дальше: %smake setup%s и %smake doctor%s\n' \
    "$C_GREEN" "$C_RESET" "$C_BOLD" "$C_RESET" "$C_BOLD" "$C_RESET"
  if [ -z "${ANDROID_HOME:-}" ] && [ "$MINIMAL" = "0" ]; then
    printf '  %sAndroid SDK не найден — APK не собрать, Linux и Windows работают.%s\n' "$C_YELLOW" "$C_RESET"
  fi
fi
