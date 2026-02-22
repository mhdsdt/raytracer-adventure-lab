# Phase 3 Requirements Specification

## Project: `raytracer-adventure-lab`

## Phase: Phase 3 — Glass, Environment Maps, and Visual Quality

## Version: 1.0

### 1. Purpose

Phase 3 delivers the largest visual quality leap in the project so far:

- Glass/dielectric materials with physically-based refraction
- HDR environment map lighting replacing the flat gradient sky
- Tonemapping for proper HDR display
- Procedural textures for visual anchoring
- Performance safety for complex light paths

### 2. Requirements

#### 2.1 Glass/Dielectric Material

- A new `Dielectric` material type must be added.
- It must implement Snell's law for refraction.
- It must implement Schlick's approximation for Fresnel reflectance.
- It must handle total internal reflection when the angle exceeds the critical angle.
- It must support a configurable index of refraction (IOR).
- It must correctly handle rays entering and exiting the medium using the existing `front_face` hit data.
- The material must support an optional tint color for colored glass.

#### 2.2 HDR Environment Map

- The renderer must support loading `.hdr` (Radiance RGBE) environment maps.
- The environment map must be sampled using equirectangular projection when a ray escapes the scene.
- Scenes must be able to specify an environment map path or fall back to the gradient sky.
- At least one bundled HDR environment map must ship with the project for out-of-box use.
- The environment map must contribute proper HDR lighting to the scene.

#### 2.3 Tonemapping

- The renderer output must be tonemapped before display.
- Reinhard tonemapping is sufficient for Phase 3.
- The tonemapper must prevent HDR values from clipping to white.
- An exposure control parameter must be available.

#### 2.4 Procedural Ground Texture

- A `CheckerPattern` material variant or texture must be supported.
- The checker pattern must be configurable with two colors and a scale.
- It must be applicable to any diffuse surface (typically the ground sphere).

#### 2.5 Russian Roulette Path Termination

- After a configurable minimum bounce count, paths must be randomly terminated based on throughput energy.
- Terminated paths must be properly weighted to maintain an unbiased result.
- This must keep render time bounded for glass-heavy scenes without visible quality loss.

#### 2.6 Glass Showcase Scene

- A new official demo scene must be added featuring glass objects.
- The scene must clearly demonstrate: refraction, reflection (Fresnel), colored glass, and the environment map.
- The scene must have at least 2 camera presets.

#### 2.7 Runtime Scene Switching

- The user must be able to cycle through available scenes at runtime using a keyboard key (S).
- Scene switching must reset accumulation and rebuild the render session.

### 3. Non-Requirements

- Complex caustics rendering (importance sampling for caustics is Phase 7+).
- Dispersion / chromatic aberration.
- Nested dielectrics (one glass inside another).
- GPU rendering (Phase 4).

### 4. Success Criteria

- Glass spheres visibly refract objects behind them and the environment.
- Fresnel effect is visible (glass is more reflective at grazing angles).
- HDR environment map lights scenes realistically.
- Tonemapped output shows detail in both bright and dark areas.
- Checker ground pattern is clearly visible.
- Stress test scene with glass objects renders without timeout or crash.
- Scene switching works at runtime.

### 5. Definition of Done

- Glass material renders correctly in at least one official scene.
- HDR environment map is loaded and used in at least one scene.
- Tonemapping is active for all output (window and PNG export).
- Checker texture is visible on at least one ground surface.
- Russian roulette is active and prevents runaway bounce counts.
- Glass showcase scene is captured and verified via PNG export.
- Runtime scene switching works with S key.
- All Phase 1-2 scenes render without regression.
