# wallgen — сборка, тесты и очистка.
#
#   make                  справка
#   make setup            поставить недостающие компоненты Rust
#   make all              собрать Linux + Windows + Android
#   make release          релизные бинарники для Linux
#   make apk              собрать APK
#   make test             прогнать тесты
#   make clean            убрать артефакты сборки
#   make distclean        убрать всё сгенерированное (включая target/)
#
# Окружение (ANDROID_HOME, NDK, JAVA_HOME, GRADLE_BIN) настраивается
# автоматически через env.sh. Переопределить можно так:
#   make apk ANDROID_HOME=/opt/android-sdk

SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
.DEFAULT_GOAL := help

# ---------------------------------------------------------------- переменные
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP_ID  := com.wallgen.live
DIST    := dist

# NDK-версия: можно переопределить `make apk ANDROID_NDK_VERSION=...`
ANDROID_NDK_VERSION ?= 27.2.12479018

# Имена артефактов
LINUX_BINS   := wallgen wallgen-gui wallgen-live
WINDOWS_BINS := wallgen.exe wallgen-gui.exe wallgen-live.exe

# Цвета: настоящие ESC-байты, чтобы работали и в одинарных кавычках
C_RESET := [0m
C_BOLD  := [1m
C_DIM   := [2m
C_GREEN := [32m
C_BLUE  := [36m
C_RED   := [31m
C_YELLOW:= [33m

.PHONY: help doctor env setup catalog sync-assets \
        build release windows android-libs apk android all \
        test fmt clippy check \
        run-gui run-live install-apk emulator devices contact-sheet \
        dist clean clean-android clean-rust distclean

# ---------------------------------------------------------------- справка
help:
	@printf '%s\n' "$(C_BOLD)wallgen$(C_RESET) — сборка и обслуживание"
	@printf '\n'
	@printf '  %sОкружение%s\n' "$(C_BLUE)" "$(C_RESET)"
	@printf '    %-18s %s\n' "make doctor"        "проверить инструменты и пути"
	@printf '    %-18s %s\n' "make env"           "показать переменные окружения"
	@printf '    %-18s %s\n' "make setup"         "добавить Rust-таргеты, собрать каталог"
	@printf '\n'
	@printf '  %sСборка%s\n' "$(C_BLUE)" "$(C_RESET)"
	@printf '    %-18s %s\n' "make build"         "debug-сборка для Linux"
	@printf '    %-18s %s\n' "make release"       "release: wallgen, wallgen-gui, wallgen-live"
	@printf '    %-18s %s\n' "make windows"       "release .exe для Windows"
	@printf '    %-18s %s\n' "make android-libs"  "нативные .so (arm64 + x86_64)"
	@printf '    %-18s %s\n' "make apk"           "APK (включая android-libs)"
	@printf '    %-18s %s\n' "make all"           "Linux + Windows + APK"
	@printf '    %-18s %s\n' "make dist"          "сложить готовые файлы в $(DIST)/"
	@printf '\n'
	@printf '  %sПроверки%s\n' "$(C_BLUE)" "$(C_RESET)"
	@printf '    %-18s %s\n' "make test"          "cargo test"
	@printf '    %-18s %s\n' "make check"         "быстрая проверка компиляции"
	@printf '    %-18s %s\n' "make fmt"           "cargo fmt"
	@printf '    %-18s %s\n' "make clippy"        "cargo clippy (если установлен)"
	@printf '\n'
	@printf '  %sЗапуск%s\n' "$(C_BLUE)" "$(C_RESET)"
	@printf '    %-18s %s\n' "make run-gui"       "редактор"
	@printf '    %-18s %s\n' "make run-live"      "живые обои"
	@printf '    %-18s %s\n' "make install-apk"   "установить APK на устройство"
	@printf '    %-18s %s\n' "make emulator"      "запустить эмулятор Android (нужен AVD wallgen)"
	@printf '    %-18s %s\n' "make devices"       "список подключённых устройств"
	@printf '    %-18s %s\n' "make contact-sheet" "витрина шаблонов в docs/"
	@printf '\n'
	@printf '  %sОчистка%s\n' "$(C_BLUE)" "$(C_RESET)"
	@printf '    %-18s %s\n' "make clean"         "target/, build/, .gradle, .so"
	@printf '    %-18s %s\n' "make distclean"     "плюс кэши Gradle и картинки"
	@printf '\n'
	@printf '  %sКаталог шаблонов%s\n' "$(C_BLUE)" "$(C_RESET)"
	@printf '    %-18s %s\n' "make catalog"       "перегенерировать index.json и assets"
	@printf '\n'
	@printf '  Версия: %s\n' "$(VERSION)"

# ---------------------------------------------------------------- окружение
env:
	@source ./env.sh

doctor:
	@source ./env.sh || true
	@echo
	@printf '%s\n' "$(C_BOLD)Проверка сборки$(C_RESET)"
	@fail=0; \
	need() { if command -v "$$1" >/dev/null 2>&1; then printf '  $(C_GREEN)✓$(C_RESET) %-16s %s\n' "$$1" "$$(command -v "$$1")"; else printf '  $(C_RED)✗$(C_RESET) %-16s %s\n' "$$1" "не найден"; fail=1; fi; }; \
	need cargo; need rustc; need python3; need java; \
	echo; \
	printf '%s\n' "$(C_BOLD)Необязательные$(C_RESET)"; \
	opt() { if command -v "$$1" >/dev/null 2>&1; then printf '  $(C_GREEN)✓$(C_RESET) %-16s %s\n' "$$1" "$$(command -v "$$1")"; else printf '  $(C_DIM)·$(C_RESET) %-16s %s\n' "$$1" "$$2"; fi; }; \
	opt adb "нет — установка APK недоступна"; \
	opt ffmpeg "нет — экспорт видео недоступен"; \
	opt x86_64-w64-mingw32-gcc "нет — Windows-сборка недоступна"; \
	opt clippy "нет — make clippy недоступен"; \
	opt parec "нет — захват звука на Linux недоступен"; \
	echo; \
	printf '%s\n' "$(C_BOLD)Rust-таргеты$(C_RESET)"; \
	for t in x86_64-unknown-linux-gnu x86_64-pc-windows-gnu aarch64-linux-android x86_64-linux-android; do \
	  if rustup target list --installed 2>/dev/null | grep -qx "$$t"; then \
	    printf '  $(C_GREEN)✓$(C_RESET) %s\n' "$$t"; \
	  else \
	    printf '  $(C_DIM)·$(C_RESET) %-26s %s\n' "$$t" "нет (make setup)"; \
	  fi; \
	done; \
	echo; \
	exit $$fail

setup:
	@source ./env.sh
	@echo "==> Rust-таргеты"
	@rustup target add x86_64-pc-windows-gnu aarch64-linux-android x86_64-linux-android
	@echo "==> Каталог шаблонов"
	@python3 scripts/gen-catalog.py
	@echo
	@printf '%s\n' "$(C_GREEN)Готово.$(C_RESET) Дальше: make doctor"

# ---------------------------------------------------------------- шаблоны
catalog sync-assets:
	@python3 scripts/gen-catalog.py

# ---------------------------------------------------------------- Linux
build:
	@source ./env.sh
	@echo "==> debug (Linux)"
	@cargo build -p wallgen-cli -p wallgen-app -p wallgen-live

release:
	@source ./env.sh
	@echo "==> release (Linux)"
	@cargo build --release \
	  -p wallgen-cli -p wallgen-app -p wallgen-live
	@echo
	@for b in $(LINUX_BINS); do \
	  f="target/release/$$b"; \
	  [ -x "$$f" ] && printf '  $(C_GREEN)✓$(C_RESET) %-16s %s\n' "$$b" "$$(du -h "$$f" | cut -f1)"; \
	done

# ---------------------------------------------------------------- Windows
windows:
	@source ./env.sh
	@command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1 || { \
	  printf '$(C_RED)Нет mingw.$(C_RESET) Установите: sudo apt install gcc-mingw-w64-x86-64\n'; exit 1; }
	@rustup target add x86_64-pc-windows-gnu >/dev/null 2>&1 || true
	@echo "==> release (Windows)"
	@cargo build --release --target x86_64-pc-windows-gnu \
	  -p wallgen-cli -p wallgen-app -p wallgen-live
	@echo
	@for b in $(WINDOWS_BINS); do \
	  f="target/x86_64-pc-windows-gnu/release/$$b"; \
	  [ -f "$$f" ] && printf '  $(C_GREEN)✓$(C_RESET) %-18s %s\n' "$$b" "$$(du -h "$$f" | cut -f1)"; \
	done

# ---------------------------------------------------------------- Android
android-libs:
	@source ./env.sh
	@[ -d "$$ANDROID_NDK_HOME" ] || { \
	  printf '$(C_RED)Нет NDK.$(C_RESET) Ожидался %s\n' "$$ANDROID_NDK_HOME"; \
	  printf 'Установите: sdkmanager "ndk;%s"\n' "$(ANDROID_NDK_VERSION)"; exit 1; }
	@echo "==> нативные библиотеки"
	@cargo build --release --target aarch64-linux-android -p wallgen-android
	@cargo build --release --target x86_64-linux-android -p wallgen-android
	@mkdir -p android/app/src/main/jniLibs/arm64-v8a android/app/src/main/jniLibs/x86_64
	@cp target/aarch64-linux-android/release/libwallgen_android.so android/app/src/main/jniLibs/arm64-v8a/
	@cp target/x86_64-linux-android/release/libwallgen_android.so android/app/src/main/jniLibs/x86_64/
	@for a in arm64-v8a x86_64; do \
	  f="android/app/src/main/jniLibs/$$a/libwallgen_android.so"; \
	  printf '  $(C_GREEN)✓$(C_RESET) %-10s %s\n' "$$a" "$$(du -h "$$f" | cut -f1)"; \
	done

apk android: android-libs
	@source ./env.sh
	@[ -n "$$GRADLE_BIN" ] || { \
	  printf '$(C_RED)Нет Gradle.$(C_RESET) Установите gradle или задайте GRADLE_BIN\n'; exit 1; }
	@echo "==> каталог шаблонов"
	@python3 scripts/gen-catalog.py
	@echo "==> APK"
	@( cd android && "$$GRADLE_BIN" assembleDebug --no-daemon -q )
	@f=android/app/build/outputs/apk/debug/app-debug.apk; \
	if [ -f "$$f" ]; then \
	  printf '\n  $(C_GREEN)✓$(C_RESET) %s (%s)\n' "$$f" "$$(du -h "$$f" | cut -f1)"; \
	  printf '  Установка: make install-apk\n'; \
	else \
	  printf '$(C_RED)APK не найден$(C_RESET)\n'; exit 1; \
	fi

install-apk:
	@source ./env.sh
	@command -v adb >/dev/null 2>&1 || { printf '$(C_RED)Нет adb$(C_RESET)\n'; exit 1; }
	@f=android/app/build/outputs/apk/debug/app-debug.apk; \
	[ -f "$$f" ] || { printf 'Сначала: $(C_BOLD)make apk$(C_RESET)\n'; exit 1; }; \
	if ! adb get-state >/dev/null 2>&1; then \
	  printf '$(C_RED)Нет подключённого устройства.$(C_RESET)\n'; \
	  printf '  Подключите телефон по USB (с отладкой) или запустите: $(C_BOLD)make emulator$(C_RESET)\n'; \
	  exit 1; \
	fi; \
	adb install -r "$$f"

# Запуск эмулятора Android (если он установлен)
emulator:
	@source ./env.sh
	@command -v emulator >/dev/null 2>&1 || { \
	  printf '$(C_RED)Эмулятор не найден.$(C_RESET) Установите: sdkmanager emulator "system-images;android-35;google_apis;x86_64"\n'; exit 1; }
	@avd="$${WALLGEN_AVD:-wallgen}"; \
	if ! emulator -list-avds 2>/dev/null | grep -qx "$$avd"; then \
	  printf 'AVD "%s" не найден. Создать: avdmanager create avd -n %s -k "system-images;android-35;google_apis;x86_64"\n' "$$avd" "$$avd"; \
	  exit 1; \
	fi; \
	echo "Запускаю эмулятор $$avd…"; \
	exec emulator -avd "$$avd" -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect

# Устройства Android
devices:
	@source ./env.sh
	@adb devices -l

all: release windows apk
	@echo
	@printf '%s\n' "$(C_GREEN)Готово: Linux, Windows, Android$(C_RESET)"

# ---------------------------------------------------------------- проверки
test:
	@source ./env.sh
	@cargo test -p wallgen-core -p wallgen-audio -p wallgen-cli -p wallgen-app -p wallgen-live

check:
	@source ./env.sh
	@cargo check -p wallgen-core -p wallgen-audio -p wallgen-cli -p wallgen-app -p wallgen-live

fmt:
	@source ./env.sh
	@if cargo fmt --version >/dev/null 2>&1; then \
	  cargo fmt --all; echo "отформатировано"; \
	else \
	  echo "rustfmt не установлен: rustup component add rustfmt"; \
	fi

clippy:
	@source ./env.sh
	@if cargo clippy --version >/dev/null 2>&1; then \
	  cargo clippy -p wallgen-core -p wallgen-audio -p wallgen-cli -p wallgen-app -p wallgen-live --all-targets; \
	else \
	  echo "clippy не установлен: rustup component add clippy"; \
	fi

# ---------------------------------------------------------------- запуск
run-gui: build
	@source ./env.sh
	@exec ./target/debug/wallgen-gui

run-live: build
	@source ./env.sh
	@cfg="$${XDG_CONFIG_HOME:-$$HOME/.config}/wallgen/live.toml"; \
	if [ -f "$$cfg" ]; then exec ./target/debug/wallgen-live --recipe "$$cfg"; \
	else exec ./target/debug/wallgen-live --recipe templates/ribbon-silk.toml; fi

contact-sheet: release
	@./target/release/wallgen contact-sheet --out docs/templates.png --thumb 300x169

# ---------------------------------------------------------------- dist
dist: release windows apk
	@mkdir -p $(DIST)/linux $(DIST)/windows $(DIST)/android
	@cp target/release/wallgen target/release/wallgen-gui target/release/wallgen-live $(DIST)/linux/
	@cp target/x86_64-pc-windows-gnu/release/*.exe $(DIST)/windows/
	@cp android/app/build/outputs/apk/debug/app-debug.apk $(DIST)/android/wallgen-$(VERSION)-debug.apk
	@printf '%s\n' "$(C_GREEN)Артефакты в $(DIST)/$(C_RESET)"
	@find $(DIST) -type f -printf '  %-48p %s\n' 2>/dev/null | sed 's/\( *[0-9]*\)$$//' || true
	@du -sh $(DIST)

# ---------------------------------------------------------------- очистка
clean-rust:
	@source ./env.sh >/dev/null 2>&1 || true
	@echo "==> cargo clean"
	@if command -v cargo >/dev/null 2>&1; then \
	  cargo clean; \
	  printf '  удалено target/ (%s)\n' "$$(du -sh target 2>/dev/null | cut -f1 || echo '0')"; \
	else \
	  rm -rf target; echo "  target/ удалён (cargo не найден)"; \
	fi

clean-android:
	@echo "==> android"
	@rm -rf android/.gradle android/build android/app/build android/.kotlin
	@rm -f android/app/src/main/jniLibs/*/*.so
	@rm -f android/local.properties


clean: clean-rust clean-android
	@echo "==> временные файлы"
	@rm -rf wallpapers
	@rm -f *.mp4 *.png 2>/dev/null || true
	@printf '%s\n' "$(C_GREEN)Готово.$(C_RESET) Исходники не тронуты."

distclean: clean
	@echo "==> генерируемое"
	@rm -rf $(DIST)
	@rm -f templates/index.json templates/generators.json templates/palettes.json
	@rm -f android/app/src/main/assets/index.json \
	       android/app/src/main/assets/generators.json \
	       android/app/src/main/assets/palettes.json
	@rm -rf android/app/src/main/assets/templates
	@printf '%s\n' "$(C_GREEN)Репозиторий очищен.$(C_RESET)"
	@printf 'Восстановить: make setup\n'
