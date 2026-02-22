# Phase 4: Interactive GUI with egui

## Overview
Replace the minifb keyboard-only interface with an eframe/egui application featuring a proper side panel for real-time controls alongside the ray-traced viewport.

## Requirements

### R1: eframe Window
- Replace minifb with eframe (egui's native framework).
- The ray-traced image is uploaded as a GPU texture each frame and displayed in the main viewport area.
- Progressive rendering continues to work: one render step per frame, texture re-uploaded after each pass.

### R2: Side Panel UI
A persistent side panel (right or left) provides the following controls:
- **Scene selector**: Dropdown listing all available scenes. Switching scenes resets accumulation.
- **Camera preset selector**: Dropdown listing camera presets for the current scene.
- **Quality preset selector**: Dropdown or radio buttons for Draft / Preview / Quality.
- **DOF control**: Dropdown or radio buttons for Off / Subtle / Strong.
- **Exposure slider**: Real-time adjustment (range ~0.1–5.0). Changes exposure without resetting accumulation (re-tonemaps existing HDR buffer).
- **Deterministic toggle**: Checkbox to enable/disable deterministic mode.
- **Reset button**: Manually clears accumulation and restarts rendering.

### R3: Render Stats Display
The side panel shows live render statistics:
- Current sample count
- Samples per second (spp/s)
- Milliseconds per sample
- Scene object count

### R4: Viewport
- The ray-traced image fills all available space not occupied by the panel.
- The render resolution matches the viewport pixel dimensions (or a fixed internal resolution).
- The viewport displays the tonemapped image updated each frame.

### R5: Headless Compatibility
- `--export-png` and `--benchmark` CLI modes must continue to work without any egui dependency in those code paths.
- egui is only used in the interactive windowed mode.

### R6: Remove Legacy Overlay
- The bitmap font overlay (overlay.rs) is replaced by egui's native text rendering in the side panel.
- Keyboard shortcuts (Q, C, D, S) may be retained as accelerators alongside the GUI controls.

### Non-Goals (Phase 4)
- GPU-accelerated ray tracing (deferred to later phase).
- Free-form window resize / dynamic viewport resolution.
- Material editing or scene graph manipulation.
