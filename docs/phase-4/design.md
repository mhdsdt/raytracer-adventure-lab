# Phase 4 Design: Interactive GUI with egui

## Architecture

### Dependency Changes
- **Remove**: `minifb`
- **Add**: `eframe` (includes `egui` and windowing/rendering backend)

### Module Changes

#### New: `src/app/gui.rs`
The eframe application struct and UI layout.

```
RayTracerApp {
    session: RenderSession,
    scene_ids: Vec<&'static str>,
    scene_index: usize,
    texture: Option<egui::TextureHandle>,
    last_sample_ms: f32,
}
```

Implements `eframe::App`:
- `update(&mut self, ctx, frame)`:
  1. Draw side panel with controls.
  2. Apply any state changes from UI (scene switch, camera, quality, etc.).
  3. Run `session.render_step()`, measure timing.
  4. Convert pixel buffer to RGBA and upload as `TextureHandle`.
  5. Draw image in central panel.
  6. Call `ctx.request_repaint()` for continuous rendering.

#### Modified: `src/app/shell.rs`
- `run()` dispatches to `gui::run_windowed()` for interactive mode.
- `run_headless_export()` and `run_benchmark()` stay unchanged (no egui).

#### Modified: `src/app/render_session.rs`
- Add `set_exposure(f32)` method that updates `scene.exposure` and refreshes the display buffer without clearing accumulation.
- Add `switch_scene(Scene)` method that replaces the scene and resets state.

#### Removed: `src/app/overlay.rs`
- Bitmap font overlay replaced by egui side panel. Module deleted.

### UI Layout

```
+-----------------------------------------------+----------+
|                                                | Scene    |
|                                                |  [v]     |
|                                                |          |
|           Ray-traced viewport                  | Camera   |
|           (1280x720 texture)                   |  [v]     |
|                                                |          |
|                                                | Render   |
|                                                |  Quality |
|                                                |  DOF     |
|                                                |  Exposure|
|                                                |  Determ. |
|                                                |  [Reset] |
|                                                |          |
|                                                | Stats    |
|                                                |  samples |
|                                                |  spp/s   |
+-----------------------------------------------+----------+
```

### Exposure Without Reset
Exposure is a tonemapping parameter applied in `update_display()`. Changing it only requires re-running tonemapping on the existing HDR accumulation buffer — no accumulation reset needed. The `reset_policy` module is updated to exclude exposure from reset triggers.

### Pixel Format Conversion
The existing `ImageBuffer` stores `Vec<u32>` as 0xRRGGBB. For egui's `ColorImage`, we convert to `Vec<Color32>` (RGBA). This conversion happens once per frame after `update_display()`.

### Keyboard Shortcuts
Retained as accelerators alongside GUI controls:
- S = next scene, Q = cycle quality, C = cycle camera, D = cycle DOF, Esc = quit

### Render Resolution
Fixed at launch config resolution (1280x720 default, 960x540 with --dev-resolution). The egui image widget scales to fit the available viewport space while preserving aspect ratio.
