#!/usr/bin/env bash
# Сборка всего: Linux, Windows, Android.
set -e
cd "$(dirname "$0")"

echo "=== Linux ==="
cargo build --release

echo "=== Windows (x86_64-pc-windows-gnu) ==="
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu

echo "=== Android (arm64 + x86_64) ==="
: "${ANDROID_HOME:?нужен ANDROID_HOME}"
: "${ANDROID_NDK_HOME:?нужен ANDROID_NDK_HOME}"
rustup target add aarch64-linux-android x86_64-linux-android
cargo build --release --target aarch64-linux-android -p wallgen-android
cargo build --release --target x86_64-linux-android -p wallgen-android
cp target/aarch64-linux-android/release/libwallgen_android.so android/app/src/main/jniLibs/arm64-v8a/
cp target/x86_64-linux-android/release/libwallgen_android.so android/app/src/main/jniLibs/x86_64/
( cd android && gradle assembleDebug )

echo
echo "Готово:"
ls -1 target/release/wallgen target/release/wallgen-gui target/release/wallgen-live
ls -1 target/x86_64-pc-windows-gnu/release/*.exe
ls -1 android/app/build/outputs/apk/debug/*.apk
