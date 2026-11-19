#!/usr/bin/env bash
# Запуск приложения (Linux). На Windows: wallgen-gui.exe
set -e
cd "$(dirname "$0")"
BIN=target/release/wallgen-gui
[ -x "$BIN" ] || BIN=target/debug/wallgen-gui
exec "$BIN" "$@"
