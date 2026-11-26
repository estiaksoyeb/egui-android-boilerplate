#!/bin/bash
# Build the Rust/egui UI as libmain.so and drop it into the Android project's jniLibs.
#
# Only two things are required and they are already provided by the environment:
#   - $ANDROID_NDK_ROOT (or $ANDROID_NDK_HOME) pointing at an installed NDK
#   - the aarch64-linux-android Rust target (rustup target add aarch64-linux-android)
#
# Everything else (toolchain PATH, linker, ar, CC) is derived from $ANDROID_NDK_ROOT.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"          # .../rustbasedapp-ft-egui
RUST_DIR="$HERE/rust"
JNI_DIR="$HERE/app/src/main/jniLibs/arm64-v8a"

NDK="${ANDROID_NDK_ROOT:-${ANDROID_NDK_HOME:-}}"
if [ -z "$NDK" ] || [ ! -d "$NDK" ]; then
  echo "ERROR: ANDROID_NDK_ROOT / ANDROID_NDK_HOME is not set to a valid NDK." >&2
  exit 1
fi

TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
export PATH="$TOOLCHAIN:$PATH"

echo "==> NDK:        $NDK"
echo "==> toolchain:  $TOOLCHAIN"
echo "==> building libmain.so (aarch64-linux-android, release)"

cd "$RUST_DIR"
cargo build --release --target aarch64-linux-android

SO="$RUST_DIR/target/aarch64-linux-android/release/libmain.so"
if [ ! -f "$SO" ]; then
  echo "ERROR: expected $SO but it wasn't produced." >&2
  exit 1
fi

mkdir -p "$JNI_DIR"
cp "$SO" "$JNI_DIR/libmain.so"
echo "==> installed:  app/src/main/jniLibs/arm64-v8a/libmain.so"
ls -lh "$JNI_DIR/libmain.so"
