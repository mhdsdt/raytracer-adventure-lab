# Phase 2 Requirements Specification

## Project: `raytracer-adventure-lab`

## Phase: Phase 2 — Performance, Scalability, and Observability

## Version: 1.0

### 1. Purpose

Phase 2 builds on the working Phase 1 path tracer to add:

- Programmatic render verification (headless PNG export)
- Acceleration structures for scalable intersection testing
- A stress-test scene that proves scalability beyond Phase 1's small scenes
- Improved benchmark and diagnostic output

Phase 1 behavior must be fully preserved. No visual regressions are acceptable.

### 2. Phase 2 Goal

Make the renderer capable of handling scenes with hundreds of objects at interactive rates, while adding headless export so renders can be verified programmatically.

### 3. Requirements

#### 3.1 Headless PNG Export (Observability)

- The CLI must accept an `--export-png <FILEPATH>` flag.
- When `--export-png` is provided, the app must bypass window creation entirely.
- The renderer must run in memory, accumulating samples until a target count is reached.
- The target sample count must be controllable via a `--samples <N>` flag (default: 64).
- The final accumulated image must be written to the specified path as a PNG file.
- The export must use the same sRGB gamma-corrected output as the window display.
- The app must print progress and timing to stdout during headless export.

#### 3.2 BVH Acceleration Structure

- The renderer must use a bounding volume hierarchy (BVH) for ray-scene intersection.
- The BVH must be built once at scene load time from the scene's object list.
- The BVH must use axis-aligned bounding boxes (AABBs) as bounding volumes.
- A simple partitioning strategy (midpoint split or similar) is sufficient.
- The BVH must be transparent to the rest of the pipeline — `Scene::hit()` must retain its existing interface.
- All existing geometry types (spheres, triangles) must be supported by the BVH.

#### 3.3 Stress-Test Scene

- A new stress-test scene must be added to the scene catalog.
- The scene must contain at least 200 objects (mix of spheres and triangles).
- The scene must include material variety (diffuse, specular, glossy, emissive).
- The scene must have at least 2 camera presets.
- The scene must be usable for benchmarking BVH vs. no-BVH performance.

#### 3.4 Benchmark and Diagnostic Improvements

- Benchmark mode must print per-sample render time (not just cumulative average).
- The startup summary must print the total object count for the selected scene.
- The overlay must show the current per-sample render time in milliseconds.

#### 3.5 Minor Optimizations

- The overlay must be rendered in-place on the display buffer, eliminating the per-frame full-buffer clone.

### 4. Non-Requirements (Out of Scope)

- SAH (Surface Area Heuristic) partitioning — midpoint split is sufficient.
- Dynamic BVH updates — scenes are static.
- File-based scene loading — procedural scene generation is sufficient.
- GPU rendering — CPU + rayon is the target for Phase 2.
- New material types beyond Phase 1.

### 5. Success Criteria

- Headless PNG export produces correct images verifiable by visual inspection.
- The stress-test scene (200+ objects) renders at measurably higher spp/s with BVH than without.
- All 3 original Phase 1 scenes produce identical results (no regressions).
- Benchmark mode provides clear per-sample timing data.

### 6. Definition of Done

- `--export-png` flag works for all scenes, producing correct PNG output.
- `--samples` flag controls headless export target.
- BVH acceleration is active for all scenes.
- Stress-test scene exists in the catalog and is selectable via CLI.
- Benchmark output includes per-sample timing.
- Startup summary includes object count.
- Overlay shows per-sample render time.
- Overlay is rendered in-place (no frame clone).
- All Phase 1 scenes render without visual regression.
