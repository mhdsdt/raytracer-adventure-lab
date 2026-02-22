use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;

use super::accumulation::AccumulationBuffer;
use super::camera::Camera;
use super::math::Color;
use super::scene::Scene;

/// Render configuration derived from quality profile.
#[derive(Debug, Clone)]
pub struct RenderProfile {
    pub max_bounces: u32,
}

/// Minimum bounces before Russian roulette kicks in.
const MIN_BOUNCES_BEFORE_RR: u32 = 3;

/// Maximum per-sample radiance per channel. Clamps fireflies from bright
/// HDR hotspots amplified through glass caustics and Russian roulette.
const FIREFLY_CLAMP: f32 = 10.0;

/// Render one full sample pass in parallel and merge into the accumulation buffer.
pub fn render_sample_pass(
    scene: &Scene,
    camera: &Camera,
    profile: &RenderProfile,
    accumulation: &mut AccumulationBuffer,
    sample_index: u32,
    deterministic: bool,
) {
    let width = accumulation.width;
    let height = accumulation.height;
    let max_bounces = profile.max_bounces;

    let mut pixel_colors = vec![Color::BLACK; (width * height) as usize];

    pixel_colors
        .par_chunks_mut(width as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let mut rng = if deterministic {
                ChaCha8Rng::seed_from_u64(
                    y as u64 * 100_003 + sample_index as u64 * 1_000_000_007,
                )
            } else {
                ChaCha8Rng::from_rng(rand::thread_rng()).unwrap()
            };

            for x in 0..width {
                let jitter_x: f32 = rng.gen();
                let jitter_y: f32 = rng.gen();
                let ray =
                    camera.get_ray(x, y as u32, width, height, jitter_x, jitter_y, &mut rng);
                let color = trace_ray(scene, &ray, max_bounces, &mut rng);
                row[x as usize] = clamp_fireflies(color);
            }
        });

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize;
            accumulation.add_sample(x, y, pixel_colors[idx]);
        }
    }
    accumulation.increment_sample_count();
}

/// Clamp per-sample color to suppress firefly outliers.
fn clamp_fireflies(color: Color) -> Color {
    Color::rgb(
        color.r().min(FIREFLY_CLAMP),
        color.g().min(FIREFLY_CLAMP),
        color.b().min(FIREFLY_CLAMP),
    )
}

/// Trace a single ray with Russian roulette path termination.
fn trace_ray<R: Rng>(scene: &Scene, ray: &super::math::Ray, max_bounces: u32, rng: &mut R) -> Color {
    let mut current_ray = *ray;
    let mut accumulated_light = Color::BLACK;
    let mut throughput = Color::WHITE;

    for bounce in 0..=max_bounces {
        if let Some(hit) = scene.hit(&current_ray, 0.001, f32::MAX) {
            let material = &scene.materials[hit.material_index];

            let emitted = material.emitted();
            accumulated_light += throughput * emitted;

            if let Some(scatter) = material.scatter(&current_ray, &hit, rng) {
                throughput = throughput * scatter.attenuation;

                // Russian roulette after minimum bounces
                if bounce >= MIN_BOUNCES_BEFORE_RR {
                    let survival = throughput.r().max(throughput.g()).max(throughput.b()).clamp(0.05, 0.95);
                    if rng.gen::<f32>() > survival {
                        break; // terminate path
                    }
                    throughput = throughput / survival; // compensate for termination probability
                }

                current_ray = scatter.scattered_ray;
            } else {
                break;
            }
        } else {
            // Sky / environment map contribution
            accumulated_light += throughput * scene.sample_environment(&current_ray);
            break;
        }
    }

    accumulated_light
}
