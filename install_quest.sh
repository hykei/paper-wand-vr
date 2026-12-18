#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APK="${1:-$SCRIPT_DIR/dist/paper-wand-vr-quest3s.apk}"

if [[ ! -f "$APK" ]]; then
    echo "APK not found at $APK. Run ./build_quest_apk.sh first." >&2
    exit 1
fi

echo "==> Checking connected Quest 3S devices..."
adb devices

echo "==> Installing $APK..."
adb install -r "$APK"

echo "==> Launching Paper Wand VR on Quest 3S..."
adb shell am start -n com.paperwand.vr/android.app.NativeActivity
