# Paper Wand VR (v1.0.0)

A **Pure Rust** VR magic-shooting RPG foundation built specifically for **Meta Quest 3S** using **OpenXR (`openxr`)** + **Direct Vulkan 1.1 Multiview (`ash`)** with precompiled SPIR-V shaders, styled in a **Japanese paper-cartoon medieval** aesthetic.

> **Performance & Engineering Report:** See **[QUEST3S_DEV_BASELINE.md](QUEST3S_DEV_BASELINE.md)** for full Meta Quest 3S hardware benchmarks, Vulkan/OpenXR architectural notes, memory profiles, and development guidelines.

## Quest 3S Verified Performance (v1.0.0)
- **Cold startup to first VR frame:** ~0.36s (precompiled Vulkan 1.1 SPIR-V shaders)
- **Stereo rendering:** Single-pass `VK_KHR_multiview` at Quest 3S's native `1680×1760` stereo resolution (locked 72 FPS)
- **Memory footprint:** ~109 MB total PSS (~6.5 MB Native Heap + ~69 MB Vulkan Graphics)
- **APK size:** ~1.2 MB (incremental ARM64 rebuild + APK package in ~1.5s)

## Highlights
- **Japanese Paper-Cartoon Shaders** (`shaders/paper_toon.vert`, `shaders/paper_toon.frag`): 3-step anime cel shading with cool indigo shadows, fast single-tap washi paper fiber grain, and Fresnel ink contours.
- **VR Wand & Spell Grimoire** (`src/game.rs`, `src/xr_android.rs`):
  - **Right Controller (Magic Wand):** 6DoF tracked carved wooden wand with glowing elemental crystal and fluttering paper charm ribbon.
  - **Left Controller (Spell Grimoire):** Open medieval parchment tome showing all 5 elemental crystals plus live 3D HP & MP bars.
- **5 Magic Elements:**
  - **Wind (Kaze):** Fast 3-blade paper crescent fan with knockback.
  - **Fire (Hi):** Arcing cel-shaded fireball with AoE splash.
  - **Water (Mizu):** Spiraling water lance that slows enemies.
  - **Dark (Yami):** Homing shadow-curse orb with orbiting rune ring.
  - **Health (Iyashi):** Self-cast healing swirl of sakura & gold paper petals.
- **Shooting RPG Foundation:** Player HP/MP/Level/XP/Score, mana regeneration, empowered casting, wave progression, and paper-cutout medieval enemies with elemental weaknesses.
- **macOS Desktop Preview** (`src/desktop.rs`): Lightweight `winit` + `wgpu` preview sharing the exact same pure-Rust game simulation.

## Controls

### Meta Quest 3S (Touch Plus Controllers)
| Control | Action |
|---|---|
| **Right Hand Aim** | Aim Magic Wand |
| **Right Trigger** | Cast active magic spell |
| **Right Grip (Hold)** | Empower next spell (+65% damage) |
| **Right A / B** | Next / Previous magic element |
| **Left Thumbstick** | Move around the medieval courtyard |
| **Left X** | Quick-cast Health (Iyashi) magic |
| **Left Y** | Reset wave |

### macOS Desktop Preview
| Control | Action |
|---|---|
| **Left Click / Space** | Cast active magic spell |
| **1 – 5 / Mouse Wheel** | Switch Wind / Fire / Water / Dark / Health |
| **Shift (Hold)** | Empower next spell |
| **Right Click Drag / Q / E** | Look around |
| **W A S D / Arrows** | Move |
| **R** | Reset wave |

## Build & Run

### 1. Build Quest 3S APK
```bash
./build_quest_apk.sh
```
Compiles GLSL multiview shaders to SPIR-V, builds the ARM64 Rust library, packages the Android APK, and exports it to `dist/paper-wand-vr-quest3s.apk`.

### 2. Install & Launch on Quest 3S (USB with Developer Mode enabled)
```bash
./install_quest.sh
```

### 3. Run macOS Desktop Preview
```bash
./run_desktop.sh
```

## License
Licensed under the **MIT License** — see [LICENSE](LICENSE) for details.
