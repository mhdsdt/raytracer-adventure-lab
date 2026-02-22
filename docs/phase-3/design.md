# Phase 3 Design Document

## Project: `raytracer-adventure-lab`

## Phase: Phase 3 — Glass, Environment Maps, and Visual Quality

### 1. Overview

Phase 3 adds four interconnected visual upgrades:

1. Glass/dielectric material with physically-based refraction
2. HDR environment map for realistic lighting
3. Reinhard tonemapping with exposure control
4. Procedural checker texture system

Plus Russian roulette for performance, and runtime scene switching for UX.

### 2. Module Changes

#### 2.1 New: `src/core/texture.rs`

```rust
enum Texture {
    Solid { color: Color },
    Checker { color_a: Color, color_b: Color, scale: f32 },
}

impl Texture {
    fn evaluate(&self, point: Vec3) -> Color;
}
```

Checker uses `floor(point * scale)` parity to alternate colors.

#### 2.2 Modified: `src/core/material.rs`

- Replace `albedo: Color` with `albedo: Texture` in Diffuse, Specular, Glossy.
- Add new variant:

```rust
Material::Dielectric {
    ior: f32,           // Index of refraction (1.5 for glass)
    tint: Color,        // Optional colored glass
}
```

Scatter logic:
1. Compute refraction ratio based on `front_face`.
2. Compute Fresnel reflectance via Schlick approximation.
3. Randomly choose reflect or refract based on Fresnel probability.
4. Handle total internal reflection (always reflect).

#### 2.3 New: `src/core/environment.rs`

```rust
struct EnvironmentMap {
    width: u32,
    height: u32,
    pixels: Vec<Color>,  // HDR linear color data
}
```

Methods:
- `load(path) -> Result<EnvironmentMap>` — loads `.hdr` via the `image` crate.
- `sample(direction: Vec3) -> Color` — equirectangular projection lookup.

Direction to UV:
```
theta = acos(direction.y)
phi = atan2(direction.z, direction.x)
u = (phi + PI) / (2 * PI)
v = theta / PI
```

#### 2.4 New: `src/core/tonemapping.rs`

```rust
fn tonemap_reinhard(color: Color, exposure: f32) -> Color;
```

Formula: `mapped = exposed / (exposed + 1.0)` where `exposed = color * exposure`.

#### 2.5 Modified: `src/core/renderer.rs`

- `trace_ray` receives `Option<&EnvironmentMap>` for sky fallback.
- Russian roulette after `MIN_BOUNCES` (3): survival probability = max(throughput.r, throughput.g, throughput.b), clamped to [0.05, 0.95].
- Divide throughput by survival probability on survival.

#### 2.6 Modified: `src/core/scene.rs`

- `Scene` gains `env_map: Option<EnvironmentMap>`.
- `Scene::new()` takes optional env map path.

#### 2.7 New: `src/scenes/glass_showcase.rs`

Scene with:
- Checker ground
- 2-3 glass spheres (clear, colored)
- Diffuse and metallic spheres for contrast
- HDR environment map
- 2+ camera presets

#### 2.8 Modified: `src/app/shell.rs`

- S key cycles scenes via a scene list.
- Scene switch rebuilds the RenderSession entirely.

#### 2.9 Modified: `src/app/render_session.rs`

- `update_display()` applies tonemapping before `to_pixel()`.
- Default exposure = 1.0 (can be tuned per scene later).

### 3. Assets

- `assets/env_maps/` directory for HDR environment maps.
- Ship one bundled HDR (small, CC0 licensed).

### 4. Backward Compatibility

All existing scenes continue to work. Scenes without an environment map
fall back to the gradient sky. Material constructors that used `Color`
are updated to use `Texture::Solid`.
