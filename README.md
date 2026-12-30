# raytracer-adventure-lab

A physically-based progressive path tracer built in Rust. Runs interactively and headlessly on macOS via a native **Apple Silicon Metal 3.1 Hardware Ray Tracing** backend (zero-copy `egui_wgpu` interop), with a cross-platform `wgpu` compute fallback and a feature-matched multi-threaded CPU backend (`rayon`).

## Features

- **Materials & Physically-Based Shading**
  - Cosine-weighted Lambertian diffuse (solid & procedural 3D checker textures)
  - GGX microfacet metallic glossy with Heitz (2018) VNDF importance sampling & Schlick Fresnel
  - Mirror specular, emissive area lights, and dielectric glass (Snell's law + Schlick Fresnel + total internal reflection)
- **Variance Reduction**
  - Next Event Estimation (NEE) with Power-Heuristic Multiple Importance Sampling (MIS) for emissive lights and HDR environment maps
  - O(1) Vose alias-table importance sampling for HDR environment maps + bilinear filtering
  - Russian roulette path termination
- **Acceleration & Native Metal 3.1 HW RT Pipeline (macOS)**
  - Fixed-function Apple Silicon Hardware Ray Tracing compacted triangle BLAS (`intersector<triangle_data>` for primary/bounce rays, any-hit `intersector<>` for shadow rays) with global AABB slab early-rejection
  - 1-Pixel-Per-SIMD-Group Dynamic Sample Pool (`32×4` threadgroups, 2×2 pixel quads) using hardware `simd_sum` / `simd_prefix_exclusive_sum` lane refilling and zero-atomic reduction
  - Unified single-pass NEE + MIS (wave-coherent stratified light/HDR selection + `<1e-4` shadow-ray culling)
  - Zero-trig GPU-built `512×512×6` `RGBA16Float` HDR cubemap + single-load 8-byte `128×128` Standard Octahedral Vose alias table
  - Adaptive geometry specialization via Metal function constants: giant opaque sphere hoisting, SOA 4-wide `MetalSphereQuad` constant-cache packets, constant-cache flat triangles (`<= 8` tris), and auto-proportional L1-resident zero-stack 2D/3D Amanatides-Woo DDA grid for dense scenes
  - Compact FP16 shading buffers (`StorageModePrivate` + `MTLMutability::Immutable`), mixed FP16 shading/ONB/Fresnel math, and zero-reset `tonemap_main` grading
  - Cross-platform `wgpu` WGSL fallback (binned SAH BVH with leaf-ordered contiguous primitives) on non-macOS platforms
  - ACES Filmic (default) and Reinhard tonemapping with accurate `Rgba8UnormSrgb` zero-copy `egui` display
  - OBJ mesh loading (`tobj`) with barycentric smooth vertex normals
- **Interactive GUI (`eframe`/`egui`)**
  - Mouse orbit (left-drag), pan (right/middle-drag), and zoom (scroll wheel) alongside camera presets
  - Live exposure, ACES/Reinhard tonemapping, and HDR sky rotation controls
  - One-click PNG export and live throughput (`spp/s`) stats

## Run

```bash
cargo run --release
```

Opens the interactive GPU GUI and progressively accumulates up to 4,096 samples.

### Controls

| Input | Action |
|-------|--------|
| Left-drag / Right-drag / Scroll | Orbit / Pan / Zoom camera |
| `S` | Cycle scene |
| `Q` | Cycle quality (`draft` / `preview` / `quality`) |
| `C` | Cycle camera preset |
| `D` | Cycle depth of field |
| `T` | Toggle tonemapper (`ACES Filmic` / `Reinhard`) |
| `R` | Reset camera & accumulation |
| `Esc` | Quit |

### Scenes

| ID | Objects | Description |
|----|---------|-------------|
| `materials_lighting` | 8 | Material and lighting showcase (default) |
| `mixed_geometry` | 9 | Mixed spheres and triangles validation |
| `camera_dof_study` | 9 | Depth-of-field focus planes |
| `stress_test` | 314 | Dense multi-object BVH stress test |
| `glass_showcase` | 9 | Dielectric spheres with HDR environment & caustics |
| `model_showcase` | 6,772 | Three Utah teapots (silver, diffuse red, glass) with HDR environment |

### Headless Export & Benchmark

Headless modes run on the GPU by default (add `--cpu` to use the CPU backend):

```bash
# Export 256 spp @ 1280x720 on GPU
cargo run --release -- --scene model_showcase --export-png output/model_showcase.png --samples 256

# Benchmark GPU throughput
cargo run --release -- --scene model_showcase --benchmark 128

# Benchmark CPU backend
cargo run --release -- --scene model_showcase --cpu --benchmark 8 --deterministic
```

### CLI Flags

| Flag | Effect |
|------|--------|
| `--scene <id>` | Select initial scene |
| `--quality draft\|preview\|quality` | Max bounces (`4` / `8` / `16`) |
| `--tonemapper aces\|reinhard` | Tonemapping curve (default: `aces`) |
| `--dev-resolution` | Render at `960x540` instead of `1280x720` |
| `--export-png <path>` | Headless PNG render |
| `--samples <n>` | Sample count for `--export-png` (default: `64`) |
| `--benchmark <n>` | Headless timing benchmark |
| `--cpu` | Use multi-threaded CPU renderer for headless export/benchmark |
| `--deterministic` | Repeatable RNG seed for CPU renders |

## Performance (1280×720, Preview / 8 Bounces, Apple M4)

| Scene | Objects | Metal 3.1 HW RT | Previous `wgpu`/WGSL | Speedup | 256 spp Export |
|-------|---------|-----------------|----------------------|---------|----------------|
| `materials_lighting` | 8 | 1,330–1,472 spp/s | ~330–408 spp/s | **~4.0×** | 0.19 s |
| `mixed_geometry` | 9 | 965–1,138 spp/s | ~252–378 spp/s | **~3.8×** | 0.26 s |
| `camera_dof_study` | 9 | 979–1,167 spp/s | ~254–269 spp/s | **~4.3×** | 0.22 s |
| `glass_showcase` | 9 | 745–763 spp/s | ~199 spp/s | **~3.8×** | 0.51 s |
| `stress_test` | 314 | 421–437 spp/s | ~106 spp/s | **~4.1×** | 0.71 s |
| `model_showcase` | 6,772 | 623–1,047 spp/s | ~94 spp/s | **6.6–11.1×** | 0.55 s |

*Ranges reflect sustained thermal steady-state vs. cool boost clocks on a fanless 13" Apple M4 MacBook Air (10-core GPU). Headless 256 spp export times include full GPU tracing, tonemapping, readback, and PNG encoding.*

## Tests & Quality Checks

```bash
./scripts/verify.sh
```

Runs `cargo fmt --check`, strict `cargo clippy --all-targets -- -D warnings`, architecture/boundary guardrails, unit tests, and WGPU + Metal GPU radiance parity tests.

## Requirements

- Rust (tested on 1.91+)
- macOS with Metal (or any `wgpu`-supported GPU for GPU rendering; `--cpu` runs anywhere)
