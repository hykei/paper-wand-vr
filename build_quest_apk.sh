#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# Toolchain paths (Homebrew defaults on Apple Silicon, override via env if custom)
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}"
export ANDROID_HOME="${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/27.3.13750724}"
export NDK_HOME="$ANDROID_NDK_HOME"

PROFILE="${1:-release}"
CARGO_FLAGS=()
GRADLE_TASK="assembleRelease"
APK_SRC="android/app/build/outputs/apk/release/app-release.apk"
APK_OUT="dist/paper-wand-vr-quest3s.apk"

if [[ "$PROFILE" == "debug" ]]; then
    GRADLE_TASK="assembleDebug"
    APK_SRC="android/app/build/outputs/apk/debug/app-debug.apk"
    APK_OUT="dist/paper-wand-vr-quest3s-debug.apk"
else
    CARGO_FLAGS+=(--release)
fi

echo "==> [0/3] Compiling GLSL multiview shaders to Vulkan 1.1 SPIR-V..."
GLSLC="$ANDROID_NDK_HOME/shader-tools/darwin-x86_64/glslc"
if [[ -x "$GLSLC" ]]; then
    "$GLSLC" --target-env=vulkan1.1 -O shaders/paper_toon.vert -o shaders/paper_toon.vert.spv
    "$GLSLC" --target-env=vulkan1.1 -O shaders/paper_toon.frag -o shaders/paper_toon.frag.spv
fi

echo "==> [1/3] Compiling Rust native library for Meta Quest 3S (arm64-v8a, $PROFILE)..."
mkdir -p android/app/src/main/jniLibs
cargo ndk -t arm64-v8a -P 29 -o android/app/src/main/jniLibs build --lib "${CARGO_FLAGS[@]}"

# Ensure libc++_shared.so is bundled for native dependencies if needed
NDK_LIBCPP="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so"
if [[ -f "$NDK_LIBCPP" ]]; then
    cp "$NDK_LIBCPP" android/app/src/main/jniLibs/arm64-v8a/
fi

echo "==> [2/3] Packaging Android APK via Gradle ($GRADLE_TASK)..."
printf "sdk.dir=%s\n" "$ANDROID_HOME" > android/local.properties
if [[ ! -f android/gradle/wrapper/gradle-wrapper.jar ]]; then
    gradle -p android wrapper --gradle-version 8.11.1
fi
(cd android && ./gradlew "$GRADLE_TASK")

echo "==> [3/3] Exporting APK to $APK_OUT..."
mkdir -p dist
cp "$APK_SRC" "$APK_OUT"

echo ""
echo "APK ready: $SCRIPT_DIR/$APK_OUT"
echo "Install to Quest 3S via USB:"
echo "  ./install_quest.sh"
