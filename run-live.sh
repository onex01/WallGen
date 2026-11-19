#!/usr/bin/env bash
# Запуск живых обоев (Linux). Windows: wallgen-live.exe
set -e
cd "$(dirname "$0")"
BIN=target/release/wallgen-live
[ -x "$BIN" ] || BIN=target/debug/wallgen-live
CONFIG="${XDG_CONFIG_HOME:-$HOME/.config}/wallgen/live.toml"
exec "$BIN" --recipe "$CONFIG" "$@"
