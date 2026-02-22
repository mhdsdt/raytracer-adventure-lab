# Phase 5 Design: OBJ Mesh Loading & BVH Upgrade

## Architecture

### Dependency Changes
- **Add**: `tobj` (lightweight OBJ loader)

### Module Changes

#### Modified: `src/core/geometry.rs` — Triangle with Smooth Normals
```rust
pub struct Triangle {
    pub v0: Vec3, pub v1: Vec3, pub v2: Vec3,
    pub material_index: usize,
    pub normals: Option<[Vec3; 3]>,  // per-vertex normals for smooth shading
}
```

The `hit()` method changes:
- Möller–Trumbore intersection already computes barycentric coords `(u, v)`.
- If `normals` is `Some([n0, n1, n2])`, interpolate: `n = (1-u-v)*n0 + u*n1 + v*n2` then normalize.
- If `normals` is `None`, use geometric face normal as before.
- Ensure the interpolated normal faces the ray (flip if dot(ray.dir, n) > 0).

#### New: `src/core/mesh.rs` — OBJ Loading
```rust
pub fn load_obj(
    path: &str,
    material_index: usize,
    translation: Vec3,
    scale: f32,
) -> anyhow::Result<Vec<SceneObject>>
```

Pipeline:
1. `tobj::load_obj(path, &tobj::GPU_LOAD_OPTIONS)` → models
2. For each model's mesh: extract positions, normals, indices
3. Apply transform: `vertex = vertex * scale + translation`
4. Build `Triangle` with vertex normals if available
5. Return as `Vec<SceneObject::Triangle>`

#### Modified: `src/core/bvh.rs` — SAH Splitting
Replace midpoint split with binned SAH:
- 12 bins per axis
- Evaluate all 3 axes, pick best split
- Cost function: `SA_left * N_left + SA_right * N_right`
- Leaf threshold: max 4 objects
- Fallback: if no split improves over leaf cost, create leaf

#### New Scene: `src/scenes/model_showcase.rs`
- Checker ground + HDR env map
- Diffuse-material teapot (center)
- Glossy metal teapot (left, scaled slightly different)
- Glass teapot (right)
- Emissive light + ambient from env map
- Camera presets for overview and close-up

### Asset
- `assets/models/teapot.obj` — Utah teapot, public domain
