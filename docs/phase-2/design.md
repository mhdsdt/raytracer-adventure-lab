# Phase 2 Design Document

## Project: `raytracer-adventure-lab`

## Phase: Phase 2 — Performance, Scalability, and Observability

### 1. Overview

Phase 2 adds three capabilities to the existing Phase 1 codebase:

1. **Headless PNG export** — programmatic render verification without a window.
2. **BVH acceleration** — O(log n) ray-scene intersection for scalability.
3. **Stress-test scene** — 200+ objects to prove BVH effectiveness.

Plus minor improvements: per-sample timing, object count display, overlay optimization.

### 2. Module Changes

#### 2.1 New: `src/core/aabb.rs`

Axis-Aligned Bounding Box primitive.

```
struct Aabb { min: Vec3, max: Vec3 }
```

Methods:
- `hit(&self, ray, t_min, t_max) -> bool` — slab method ray-AABB test.
- `merge(a, b) -> Aabb` — union of two AABBs.
- `from_points(points) -> Aabb` — build from a set of vertices.

#### 2.2 New: `src/core/bvh.rs`

Binary BVH tree for accelerated intersection.

```
enum BvhNode {
    Leaf { object_index: usize, bounds: Aabb },
    Interior { left: Box<BvhNode>, right: Box<BvhNode>, bounds: Aabb },
}
```

Build strategy:
- Input: `&[SceneObject]` with their AABBs.
- Recursively split along the longest axis of the combined AABB.
- Split at the centroid midpoint.
- Leaf when 1 object remains.

Traversal:
- `hit(ray, t_min, t_max, objects) -> Option<HitRecord>`
- Test AABB first; if miss, skip subtree.
- Recurse into both children, tracking closest hit.

#### 2.3 Modified: `src/core/geometry.rs`

Add bounding box computation to each geometry type:

- `Sphere::aabb() -> Aabb` — center ± radius.
- `Triangle::aabb() -> Aabb` — min/max of 3 vertices.
- `SceneObject::aabb() -> Aabb` — delegates to inner type.

#### 2.4 Modified: `src/core/scene.rs`

- `Scene` gains a `bvh: BvhNode` field.
- BVH is built during `Scene` construction (new `Scene::new()` constructor).
- `Scene::hit()` delegates to `bvh.hit()` instead of linear scan.

#### 2.5 New: `src/scenes/stress_test.rs`

Procedural scene with 200+ objects:
- Ground plane sphere.
- Grid of randomly-placed spheres with varied materials.
- Scattered triangles.
- A few emissive light spheres.
- Deterministic seed for reproducibility.
- 2 camera presets.

#### 2.6 Modified: `src/app/cli.rs`

New flags:
- `--export-png <FILEPATH>` — headless PNG export path.
- `--samples <N>` — target sample count for export (default: 64).

#### 2.7 Modified: `src/app/shell.rs`

New execution path:
- If `--export-png` is set, run `run_headless_export()` instead of `run()`.
- Headless path: create RenderSession, loop N samples, write PNG, print timing.
- Benchmark mode: print per-sample time alongside cumulative stats.

#### 2.8 Modified: `src/app/overlay.rs`

- Accept `&mut [u32]` directly (the display pixel buffer).
- Shell passes `&mut session.display.pixels` — no clone.
- Add per-sample render time to overlay display.

#### 2.9 Dependencies

- Add `image = "0.25"` to Cargo.toml for PNG writing.

### 3. Data Flow

```
CLI --export-png path --samples N
  → shell::run_headless_export()
    → RenderSession::new(scene_with_bvh, ...)
    → loop N times: session.render_step()
    → export::write_png(session.display.pixels, path)
    → print timing summary
```

### 4. Performance Expectations

With BVH on the stress-test scene (200+ objects):
- Without BVH: intersection scales linearly — expect significant slowdown.
- With BVH: intersection scales logarithmically — expect near-Phase-1 spp/s rates.

### 5. Backward Compatibility

All Phase 1 scenes and behaviors are preserved. The BVH is an internal optimization — the rendering pipeline and output are identical.
