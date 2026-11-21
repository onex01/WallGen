#!/usr/bin/env bash
# Настройка окружения для сборки wallgen.
#
# Использование:
#   source ./env.sh
#
# Всё можно переопределить заранее:
#   ANDROID_HOME=/opt/android-sdk source ./env.sh
#   JAVA_HOME=/usr/lib/jvm/java-21-openjdk source ./env.sh
#   WALLGEN_ENV_QUIET=1 source ./env.sh      # без вывода статуса
#
# Скрипт ничего не устанавливает — только находит инструменты и выставляет
# переменные. Установка: ./scripts/install-deps.sh

# Скрипт может вызываться из Makefile с `set -eu`: не падаем на unset-переменных,
# но в конце возвращаем прежние флаги, чтобы не ломать дальнейшие команды.
_wallgen_old_opts="$-"
set +u

# Корень репозитория (не зависит от текущей папки)
WALLGEN_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
export WALLGEN_ROOT

# ---------------------------------------------------------------- поиск JDK
find_java_home() {
  local candidate
  for candidate in \
    "${JAVA_HOME:-}" \
    /usr/lib/jvm/java-21-openjdk-amd64 \
    /usr/lib/jvm/java-21-openjdk \
    /usr/lib/jvm/jdk-21-openjdk-amd64 \
    /usr/lib/jvm/jdk-21 \
    /usr/lib/jvm/java-17-openjdk-amd64 \
    /usr/lib/jvm/java-17-openjdk \
    /usr/lib/jvm/jdk-17 \
    /usr/lib64/jvm/java-21-openjdk \
    /usr/lib64/jvm/java-17-openjdk \
    /usr/lib64/jvm/jre-21 \
    /usr/lib64/jvm/jre-17 \
    /opt/java/openjdk \
    /opt/jdk-21* \
    /opt/jdk-17* \
    "$HOME/.jdks"/* \
    "$HOME/.sdkman/candidates/java/current"; do
    [ -n "$candidate" ] || continue
    # glob может не раскрыться — проверяем как есть
    if [ -x "$candidate/bin/java" ]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done

  # последняя попытка — вывести из `java` в PATH
  if command -v java >/dev/null 2>&1; then
    local resolved
    resolved="$(readlink -f "$(command -v java)" 2>/dev/null || true)"
    if [ -n "$resolved" ] && [ -x "$resolved" ]; then
      dirname "$(dirname "$resolved")"
      return 0
    fi
  fi
  return 1
}

# ---------------------------------------------------------------- поиск Gradle
find_gradle() {
  local candidate
  if command -v gradle >/dev/null 2>&1; then
    command -v gradle
    return 0
  fi
  for candidate in \
    "$HOME/.local/share/wallgen/gradle"/*/bin/gradle \
    /opt/gradle/*/bin/gradle \
    /usr/share/gradle/bin/gradle \
    /usr/local/gradle/bin/gradle; do
    [ -n "$candidate" ] || continue
    if [ -x "$candidate" ]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

# ---------------------------------------------------------------- поиск Android SDK
find_android_sdk() {
  local candidate
  for candidate in \
    "${ANDROID_HOME:-}" \
    "${ANDROID_SDK_ROOT:-}" \
    "$HOME/Android/sdk" \
    "$HOME/android-sdk" \
    "$HOME/Library/Android/sdk" \
    /opt/android-sdk \
    /usr/lib/android-sdk \
    /usr/local/android-sdk; do
    [ -n "$candidate" ] || continue
    if [ -d "$candidate" ]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

# ---------------------------------------------------------------- поиск NDK
find_ndk() {
  local sdk="$1"
  local candidate
  if [ -n "${ANDROID_NDK_HOME:-}" ] && [ -d "$ANDROID_NDK_HOME" ]; then
    printf '%s\n' "$ANDROID_NDK_HOME"
    return 0
  fi
  if [ -n "$sdk" ] && [ -d "$sdk/ndk" ]; then
    # самая свежая версия
    candidate="$(ls -1 "$sdk/ndk" 2>/dev/null | sort -V | tail -1)"
    if [ -n "$candidate" ] && [ -d "$sdk/ndk/$candidate" ]; then
      printf '%s\n' "$sdk/ndk/$candidate"
      return 0
    fi
  fi
  for candidate in /opt/android-ndk* /usr/lib/android-ndk "$HOME/Android/ndk"/*; do
    [ -n "$candidate" ] || continue
    if [ -d "$candidate" ]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

# ---------------------------------------------------------------- Android
ANDROID_HOME="${ANDROID_HOME:-$(find_android_sdk || true)}"
export ANDROID_HOME="${ANDROID_HOME:-}"
export ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-$ANDROID_HOME}"

ANDROID_NDK_HOME="$(find_ndk "$ANDROID_HOME" || true)"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-}"

# ---------------------------------------------------------------- Java
JAVA_HOME="$(find_java_home || true)"
export JAVA_HOME="${JAVA_HOME:-}"

# ---------------------------------------------------------------- Gradle
GRADLE_BIN="$(find_gradle || true)"
export GRADLE_BIN="${GRADLE_BIN:-}"

# ---------------------------------------------------------------- Rust
if [ -d "$HOME/.cargo/bin" ]; then
  case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) export PATH="$HOME/.cargo/bin:$PATH" ;;
  esac
fi

# ---------------------------------------------------------------- PATH
if [ -n "$ANDROID_HOME" ]; then
  export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/emulator:$PATH"
fi
if [ -n "$JAVA_HOME" ] && [ -d "$JAVA_HOME/bin" ]; then
  export PATH="$JAVA_HOME/bin:$PATH"
fi
if [ -n "$GRADLE_BIN" ]; then
  export PATH="$(dirname "$GRADLE_BIN"):$PATH"
fi

# ---------------------------------------------------------------- линкеры NDK
# Cargo читает CARGO_TARGET_<TRIPLE>_LINKER, поэтому пути не нужно
# прописывать в .cargo/config.toml — он остаётся переносимым.
#
# Имя clang зависит от версии NDK: там есть сборки под конкретный API
# (aarch64-linux-android24-clang). В новых NDK минимальный API выше,
# поэтому ищем реально существующий файл, а не угадываем «24».
_wallgen_pick_clang() {
  local bin="$1" prefix="$2"
  [ -d "$bin" ] || return 1

  # предпочитаем API 24 (совпадает с minSdk приложения)
  if [ -x "$bin/${prefix}24-clang" ]; then
    printf '%s\n' "$bin/${prefix}24-clang"
    return 0
  fi

  # иначе — самый низкий доступный API
  local found
  found="$(ls -1 "$bin/${prefix}"[0-9]*-clang 2>/dev/null | sort -V | head -1 || true)"
  if [ -n "$found" ] && [ -x "$found" ]; then
    printf '%s\n' "$found"
    return 0
  fi

  # последняя попытка — clang без указания API
  if [ -x "$bin/${prefix}-clang" ]; then
    printf '%s\n' "$bin/${prefix}-clang"
    return 0
  fi

  return 1
}

_wallgen_ndk_bin() {
  local ndk="$1" candidate
  for candidate in \
    "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin" \
    "$ndk/toolchains/llvm/prebuilt/linux-x86_64" \
    "$ndk/toolchains/llvm/prebuilt/darwin-x86_64/bin" \
    "$ndk/toolchains/llvm/prebuilt/windows-x86_64/bin"; do
    if [ -d "$candidate" ] && [ -n "$(ls -1 "$candidate"/*-clang 2>/dev/null | head -1)" ]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

WALLGEN_NDK_LINKER_ERROR=""
# сбрасываем возможные значения от предыдущего запуска
unset CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER \
      CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER \
      CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER 2>/dev/null || true
if [ -n "$ANDROID_NDK_HOME" ]; then
  _ndk_bin="$(_wallgen_ndk_bin "$ANDROID_NDK_HOME" || true)"
  if [ -z "$_ndk_bin" ]; then
    WALLGEN_NDK_LINKER_ERROR="в $ANDROID_NDK_HOME нет toolchains/llvm/prebuilt/*/bin — NDK установлен неполностью"
  else
    _cc_aarch64="$(_wallgen_pick_clang "$_ndk_bin" "aarch64-linux-android" || true)"
    _cc_armv7="$(_wallgen_pick_clang "$_ndk_bin" "armv7a-linux-androideabi" || true)"
    _cc_x86_64="$(_wallgen_pick_clang "$_ndk_bin" "x86_64-linux-android" || true)"

    [ -n "$_cc_aarch64" ] && export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$_cc_aarch64"
    [ -n "$_cc_armv7" ] && export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$_cc_armv7"
    [ -n "$_cc_x86_64" ] && export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$_cc_x86_64"

    if [ -z "$_cc_aarch64" ] || [ -z "$_cc_x86_64" ]; then
      WALLGEN_NDK_LINKER_ERROR="не найден clang для aarch64/x86_64 в $_ndk_bin"
    fi
  fi
  unset _ndk_bin _cc_aarch64 _cc_armv7 _cc_x86_64
fi
export WALLGEN_NDK_LINKER_ERROR

# ---------------------------------------------------------------- статус
if [ -z "${WALLGEN_ENV_QUIET:-}" ]; then
  _mark() {
    local value="${2:-}"
    local fallback="${3:-не найден}"
    if [ -n "$value" ] && [ -e "$value" ]; then
      printf '  \033[32m✓\033[0m %-14s %s\n' "$1" "$value"
    else
      printf '  \033[33m·\033[0m %-14s %s\n' "$1" "$fallback"
    fi
  }

  echo "wallgen: окружение"

  if command -v cargo >/dev/null 2>&1; then
    printf '  \033[32m✓\033[0m %-14s %s\n' "cargo" "$(cargo -V 2>/dev/null)"
  else
    printf '  \033[31m✗\033[0m %-14s %s\n' "cargo" "нет — ./scripts/install-deps.sh"
  fi

  _mark "JAVA_HOME"    "${JAVA_HOME:-}"    "нет JDK (Android-сборка недоступна)"
  _mark "ANDROID_HOME" "${ANDROID_HOME:-}" "нет Android SDK (Android-сборка недоступна)"
  if [ -n "${WALLGEN_NDK_LINKER_ERROR:-}" ]; then
    printf '  \033[31m✗\033[0m %-14s %s\n' "NDK" "непригоден: ${ANDROID_NDK_HOME:-}"
    printf '  %s  %s%s\n' "  " "$WALLGEN_NDK_LINKER_ERROR" ""
  else
    _mark "NDK" "${ANDROID_NDK_HOME:-}" "нет NDK (Android-сборка недоступна)"
  fi
  _mark "gradle"       "${GRADLE_BIN:-}"   "нет (Android-сборка недоступна)"


  if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
    printf '  \033[32m✓\033[0m %-14s %s\n' "mingw" "Windows-сборка доступна"
  else
    printf '  \033[33m·\033[0m %-14s %s\n' "mingw" "нет (Windows-сборка недоступна)"
  fi

  if command -v adb >/dev/null 2>&1; then
    printf '  \033[32m✓\033[0m %-14s %s\n' "adb" "$(command -v adb)"
  else
    printf '  \033[33m·\033[0m %-14s %s\n' "adb" "нет (установка APK недоступна)"
  fi
fi

# ---------------------------------------------------------------- вернуть флаги
case "$_wallgen_old_opts" in
  *u*) set -u ;;
esac
unset _wallgen_old_opts
