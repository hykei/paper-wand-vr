# Meta Quest 3S — Rust VR Development Baseline & Performance Record

> **Verified on real hardware:** Meta Quest 3S (`model: Quest_3S`, codename `panther`, serial `340YC10GBK0TX1`)
> **Date verified:** 2026-12-14
> **Reference project:** `paper-wand-vr/`

Use this document as the baseline blueprint for all future Rust VR apps and features targeting Meta Quest 3S.

---

## 1. Target Device Hardware & Runtime Profile

| Spec | Verified Value |
|---|---|
| **Headset** | Meta Quest 3S (`panther`) |
| **SoC / GPU** | Qualcomm Snapdragon XR2 Gen 2 / **Adreno 740** (mobile tile-based GPU, Vulkan 1.1+) |
| **RAM** | 8 GB LPDDR5 |
| **Display Panel** | 1832 × 1920 per eye (72 / 90 / 120 Hz) |
| **OpenXR Runtime** | Oculus `210.184.0` (Horizon OS, Android API 34) |
| **Recommended Stereo Swapchain** | **`1680 × 1760` × 2 array layers** |
| **Swapchain Color Format** | **`VK_FORMAT_R8G8B8A8_SRGB`** |
| **Tracking Reference Space** | `STAGE` (with `LOCAL` fallback) |
| **Controller Interaction Profile** | `/interaction_profiles/oculus/touch_controller` (universally maps Touch Plus on Quest 3S) |

---

## 2. Proven Architecture & Crate Stack

### Recommended Stack: Pure Rust OpenXR + Direct Vulkan 1.1 Multiview
- **Android / Quest 3S (`aarch64-linux-android`, `cdylib`):**
  - `openxr = "0.21.1"` (dynamically loads bundled Khronos `libopenxr_loader.so`)
  - `ash = "0.38"` (Direct Vulkan 1.1 + `VK_KHR_multiview`)
  - `glam = "0.29"` (math) + `bytemuck = "1.21"` (zero-copy GPU structs)
  - `android-activity = "=0.6.0"` (`features = ["native-activity"]`, exports `ANativeActivity_onCreate` via `#[unsafe(no_mangle)] pub fn android_main(app: AndroidApp)`)
  - `android_logger = "0.14"` + `log = "0.4"` (logs to `adb logcat -s PaperWandVR`)
  - `ndk-context = "0.1"`
  - **OpenXR Loader AAR (Gradle):** `org.khronos.openxr:openxr_loader_for_android:1.1.49` (automatically packages `lib/arm64-v8a/libopenxr_loader.so` and merges OpenXR `<queries>` + permissions into `AndroidManifest.xml`)
- **macOS Desktop Preview (`not(target_os = "android")`):**
  - `winit = "0.30"` + `wgpu = "29"` + `pollster = "0.4"` sharing the exact same pure-Rust `src/game.rs` simulation and `src/mesh_gen.rs` geometry.

### Why NOT `bevy_mod_openxr 0.6.0` + `bevy 0.19` + `wgpu 29` on Quest 3S
Tested directly on this Quest 3S and rejected due to:
1. **Kernel-level Adreno Vulkan crash:** `kgsl-3d0: GPU PAGE FAULT: (vk_image) was already freed` → `gpu fault threshold exceeded 3 faults in 2000 msecs` (caused by per-frame `TextureView` recreation/drop and `xrReleaseSwapchainImage` without Vulkan fence wait).
2. **Startup & memory overhead:** ~44s startup stall compiling PBR shaders, 614 MB PSS RAM, 13–22 MB APK (39.5–64 MB `.so`), and ~3–4 min Rust release rebuilds.
3. **Missing Android defaults:** `OxrInitPlugin::default()` omits `khr_android_create_instance = true`, and `bevy_winit` on Android can stall/ANR waiting for 2D `RedrawRequested` events.

---

## 3. Verified Quest 3S Performance Baseline

Measured live via `adb logcat` and `adb shell dumpsys meminfo com.paperwand.vr`:

| Metric | Bevy + wgpu (Failed) | Pure Rust OpenXR + Vulkan 1.1 (Verified Good) |
|---|---|---|
| **Cold Start → Frame #1** | ~44 seconds (then crashed) | **`0.36 seconds`** |
| **Live Stereo FPS** | Crashed / stalled | **Locked ~72 FPS** (60 frames in ~0.84s) |
| **Total Memory (`TOTAL PSS`)** | 614 MB | **`109 MB`** (out of 8,192 MB) |
| **Native Heap** | 166 MB | **`6.5 MB`** |
| **Vulkan Graphics Memory** | 386 MB | **`68.9 MB`** |
| **APK Size** | 22 MB → 13 MB | **`1.2 MB`** |
| **Native `.so` Size** | 64 MB → 39.5 MB | **`890 KB`** |
| **Incremental ARM64 + APK Build** | ~3–4 minutes | **`~1.4 seconds`** (`0.87s` cargo + `0.49s` Gradle) |
| **Draw Calls / Frame (Stereo)** | ~440+ (2 passes) | **`~112–118`** (single multiview pass) |
| **GPU Page Faults / ANRs** | Frequent | **`0`** (survived full pause/resume cycle) |

---

## 4. Mandatory Quest 3S Implementation Checklist (Never Regress)

### OpenXR & Android Lifecycle (`src/xr_android.rs`)
1. **Android Loader Init:** Call `entry.initialize_android_loader()` immediately after `openxr::Entry::load()`.
2. **Mandatory Extensions:** Enable BOTH `khr_android_create_instance = true` and `khr_vulkan_enable2 = true` when calling `entry.create_instance(...)` with `api_version = xr::Version::new(1, 0, 34)`.
3. **No 2D `winit` Loop on Android:** Pump `android_app.poll_events(timeout, ...)` directly every loop iteration (`Duration::ZERO` when running, `16ms` when paused) so Android's `NativeActivity` never triggers ANR.
4. **First-Frame Pose Guard:** Before submitting a projection layer to `frame_stream.end(...)`, verify:
   ```rust
   view_flags.contains(xr::ViewStateFlags::ORIENTATION_VALID)
       && view_flags.contains(xr::ViewStateFlags::POSITION_VALID)
   ```
   If not valid yet, end the frame with `&[]` (prevents `XR_ERROR_POSE_INVALID` on wake/startup).
5. **Session State Machine:** Handle `READY -> session.begin(PRIMARY_STEREO)`, `STOPPING -> session.end()`, `EXITING | LOSS_PENDING -> exit loop cleanly`.
6. **Touch Plus Controller Bindings:** Bind `/interaction_profiles/oculus/touch_controller` paths (`/user/hand/right/input/aim/pose`, `/user/hand/left/input/grip/pose`, `trigger/value`, `squeeze/value`, `a/click`, `b/click`, `output/haptic`, `thumbstick`, `x/click`, `y/click`).

### Direct Vulkan 1.1 Multiview Renderer (`src/vk_renderer.rs`)
1. **Single-Pass Stereo (`VK_KHR_multiview`):**
   - Enable `vk::PhysicalDeviceMultiviewFeatures { multiview: true }` on `VkDeviceCreateInfo`.
   - `VkRenderPassMultiviewCreateInfo` with `view_masks = [0b11]`, `correlation_masks = [0b11]`.
   - Swapchain: `array_size = 2`, `sample_count = 1`, `VK_FORMAT_R8G8B8A8_SRGB`.
   - Shared 2-layer `VK_FORMAT_D32_SFLOAT` depth image (`IMAGE_VIEW_TYPE_2D_ARRAY`, `layer_count = 2`).
   - `VkFramebuffer` created with **`layers = 1`** (required when multiview is enabled) and created **once** per swapchain image (never recreated per frame).
2. **Strict GPU Sync (Zero Adreno Page Faults):**
   - Wait on `VkFence` before recording/updating UBO and **wait on `VkFence` after `vkQueueSubmit` before calling `swapchain.release_image()`**.
   - On Drop/Shutdown: call `vkDeviceWaitIdle` and drop `VkRenderer` **before** dropping OpenXR `Swapchain`, `Session`, `VkDevice`, and `VkInstance`.
3. **Vulkan Projection Matrix:** Flip Y downward (`-2.0 / h`, `-(u + d) / h`) and map depth to `[0, 1]` (`-far / (far - near)`).
4. **Precompiled SPIR-V Shaders:** Compile GLSL 450 (`#extension GL_EXT_multiview : enable`) at build time via NDK `glslc --target-env=vulkan1.1 -O` and embed via `include_bytes!`.
5. **Low-Overhead Draw Path:**
   - Pack reusable static meshes into ONE vertex + index buffer.
   - Keep Push Constants `<= 128 bytes` (currently **112 bytes**, guaranteed on all Vulkan 1.1 devices).
   - Keep fragment shaders ALU-light (single-tap procedural noise, avoid `sin()`/multi-octave noise per pixel).
   - Zero runtime GPU buffer/pipeline allocations during gameplay.

### Android Manifest & Gradle (`android/`)
- `compileSdk = 34`, `minSdk = 29`, `targetSdk = 34`, `ndkVersion = "27.3.13750724"`, `abiFilters += "arm64-v8a"`.
- `packaging.jniLibs.useLegacyPackaging = true` and `pickFirsts += ["**/libc++_shared.so", "**/libopenxr_loader.so"]`.
- Bundle `libc++_shared.so` from NDK sysroot alongside `libpaper_wand_vr.so` in `jniLibs/arm64-v8a/`.
- `AndroidManifest.xml`:
  - `android.hardware.vr.headtracking` (`version="1"`, `required="true"`)
  - `android.hardware.vulkan.level` (`version="1"`, `required="true"`)
  - `com.oculus.supportedDevices` = `quest2|questpro|quest3|quest3s`
  - `com.oculus.vr.focusaware` = `true`
  - `NativeActivity` with `launchMode="singleTask"`, `screenOrientation="landscape"`, `<meta-data android:name="android.app.lib_name" android:value="paper_wand_vr" />`
  - `<intent-filter>` categories: `LAUNCHER`, `com.oculus.intent.category.VR`, `org.khronos.openxr.intent.category.IMMERSIVE_HMD`.

---

## 5. Performance Budgets for Adding New Features

To stay locked at **72–90 FPS** on Quest 3S as RPG features grow:
- **Draw calls per frame (single multiview pass):** Target **`< 200`** (currently ~115). Batch/merge static environment chunks or use GPU instancing when adding detailed props/dungeons.
- **Triangles per frame:** Target **`< 150,000`** (paper-cartoon origami style stays crisp around 10k–50k tris).
- **Memory (`TOTAL PSS`):** Keep **`< 500 MB`** (currently 109 MB; plenty of room for textures, audio banks, and 3D paper-cutout models).
- **Runtime VFX caps:** Keep bounded pools (`<= 24–40` projectiles, `<= 32–64` active particles, zero dynamic heap/GPU buffer allocation in hot loops).
- **Textures (when added):** Prefer `ASTC` / `KTX2` or compact RGBA textures with mipmaps, uploaded once at startup into a texture atlas to preserve single-pipeline batching.
- **Audio (when added):** Use lightweight Android AAudio / Oboe (`oboe` crate or `kira` + Oboe) on a separate audio thread so audio never blocks the OpenXR render loop.

---

## 6. Verified Local macOS Build Environment

Installed on this Apple Silicon Mac:
- **Rust:** `/opt/homebrew/opt/rustup/bin` (`rustc 1.100.1`, target `aarch64-linux-android`)
- **Cargo NDK:** `~/.cargo/bin/cargo-ndk` (`v4.1.2` — note v4 uses **`-P 29`** / `--platform 29`, NOT `-p`)
- **JDK:** `/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home` (use JDK 17 for Gradle 8.11.1 + AGP 8.7.3)
- **Android SDK:** `/opt/homebrew/share/android-commandlinetools` (`platforms;android-34`, `build-tools;34.0.0`)
- **Android NDK:** `/opt/homebrew/share/android-commandlinetools/ndk/27.3.13750724`
- **SPIR-V Compiler:** `$ANDROID_NDK_HOME/shader-tools/darwin-x86_64/glslc`
- **ADB:** `/opt/homebrew/bin/adb`

### Quick Commands
```bash
cd paper-wand-vr

# Build SPIR-V shaders + ARM64 .so + signed Quest 3S APK (~1.5s incremental)
./build_quest_apk.sh

# Sideload & launch on USB-connected Quest 3S
./install_quest.sh

# Live debug logs & memory check on Quest 3S
adb logcat -s PaperWandVR:* kgsl-3d0:E
adb shell dumpsys meminfo com.paperwand.vr | grep -E "TOTAL PSS|Native Heap:|Graphics:"

# Fast macOS desktop preview
./run_desktop.sh
```
