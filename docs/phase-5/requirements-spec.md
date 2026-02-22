# Phase 5: OBJ Mesh Loading & BVH Upgrade

## Overview
Add OBJ mesh loading to support real 3D models, upgrade the BVH to SAH splitting for performance with dense meshes, and implement smooth shading via interpolated vertex normals.

## Requirements

### R1: OBJ File Loading
- Load `.obj` files using the `tobj` crate.
- Extract vertex positions, vertex normals, and face indices.
- If normals are missing, compute face normals from triangle geometry.
- Support meshes with tens of thousands of triangles.

### R2: Smooth Shading
- Store per-vertex normals on triangles loaded from OBJ files.
- Interpolate normals at hit points using barycentric coordinates.
- Fall back to geometric (flat) face normal when vertex normals are absent.
- Smooth-shaded surfaces should appear curved, not faceted.

### R3: Mesh Transforms
- Support positioning meshes in the scene via a translation offset.
- Support uniform scaling.
- Transforms are applied at load time (baked into vertex positions).

### R4: SAH BVH
- Replace midpoint-split BVH with Surface Area Heuristic (SAH) splitting.
- SAH evaluates candidate split positions and picks the one minimizing expected traversal cost.
- Must handle scenes from 9 objects to 50k+ triangles efficiently.

### R5: Model Showcase Scene
- New scene: "Model Showcase" featuring at least one loaded OBJ model.
- Bundle a small public-domain OBJ model (e.g., Utah teapot) in `assets/models/`.
- Scene includes checker ground, HDR environment map, and varied materials on model instances.

### R6: GUI Integration
- The scene selector dropdown automatically includes the new scene.
- Stats panel shows object/triangle count correctly for mesh-heavy scenes.

### Non-Goals (Phase 5)
- Texture coordinate mapping / UV textures (deferred).
- Multi-material OBJ support (single material per mesh instance).
- OBJ material library (.mtl) parsing.
- Two-level BVH / mesh instancing.
