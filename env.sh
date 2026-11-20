#!/usr/bin/env bash
# Настройка окружения для сборки wallgen.
#
# Использование:
#   source ./env.sh
#
# Переменные можно переопределить заранее:
#   ANDROID_HOME=/opt/android-sdk source ./env.sh
#   WALLGEN_ENV_QUIET=1 source ./env.sh      # без вывода статуса

# Корень репозитория (не зависит от текущей папки)
WALLGEN_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
export WALLGEN_ROOT

# ---------------------------------------------------------------- Android
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/sdk}"
ANDROID_NDK_VERSION="${ANDROID_NDK_VERSION:-27.2.12479018}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/$ANDROID_NDK_VERSION}"
export ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-$ANDROID_HOME}"

# ---------------------------------------------------------------- Java
if [ -z "${JAVA_HOME:-}" ]; then
  for candidate in \
    /usr/lib/jvm/java-21-openjdk-amd64 \
    /usr/lib/jvm/java-17-openjdk-amd64 \
    /usr/lib/jvm/java-21-openjdk \
    /usr/lib/jvm/java-17-openjdk; do
    if [ -d "$candidate" ]; then
      export JAVA_HOME="$candidate"
      break
    fi
  done
fi

# ---------------------------------------------------------------- Gradle
if [ -z "${GRADLE_BIN:-}" ]; then
  if command -v gradle >/dev/null 2>&1; then
    GRADLE_BIN="$(command -v gradle)"
  elif [ -x /opt/gradle/gradle-8.13/bin/gradle ]; then
    GRADLE_BIN=/opt/gradle/gradle-8.13/bin/gradle
  fi
fi
export GRADLE_BIN="${GRADLE_BIN:-}"

# ---------------------------------------------------------------- Rust
if [ -d "$HOME/.cargo/bin" ]; then
  case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) export PATH="$HOME/.cargo/bin:$PATH" ;;
  esac
fi

# ---------------------------------------------------------------- PATH
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/emulator:$PATH"
if [ -n "$GRADLE_BIN" ]; then
  export PATH="$(dirname "$GRADLE_BIN"):$PATH"
fi

# ---------------------------------------------------------------- линкеры NDK
# Cargo читает CARGO_TARGET_<TRIPLE>_LINKER, поэтому пути не нужно
# прописывать в .cargo/config.toml — он остаётся переносимым.
NDK_BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
if [ -d "$NDK_BIN" ]; then
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_BIN/aarch64-linux-android24-clang"
  export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$NDK_BIN/armv7a-linux-androideabi24-clang"
  export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK_BIN/x86_64-linux-android24-clang"
fi

# ---------------------------------------------------------------- статус
if [ -z "${WALLGEN_ENV_QUIET:-}" ]; then
  mark() { if [ -e "$2" ]; then printf '  \033[32m✓\033[0m %-14s %s\n' "$1" "$2"; else printf '  \033[31m✗\033[0m %-14s %s\n' "$1" "${3:-$2}"; fi; }
  echo "wallgen: окружение"
  command -v cargo >/dev/null 2>&1 && printf '  \033[32m✓\033[0m %-14s %s\n' "cargo" "$(cargo -V 2>/dev/null)" || printf '  \033[31m✗\033[0m cargo не найден\n'
  mark "JAVA_HOME"   "$JAVA_HOME"
  mark "ANDROID_HOME" "$ANDROID_HOME"
  mark "NDK"         "$ANDROID_NDK_HOME"
  mark "gradle"      "$GRADLE_BIN" "не найден (Android-сборка недоступна)"
  command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1 \
    && printf '  \033[32m✓\033[0m %-14s %s\n' "mingw" "Windows-сборка доступна" \
    || printf '  \033[33m·\033[0m %-14s %s\n' "mingw" "нет (Windows-сборка недоступна)"
  command -v adb >/dev/null 2>&1 \
    && printf '  \033[32m✓\033[0m %-14s %s\n' "adb" "$(command -v adb)" \
    || printf '  \033[33m·\033[0m %-14s %s\n' "adb" "нет (установка APK недоступна)"
fi
