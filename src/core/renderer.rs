use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;

use super::accumulation::AccumulationBuffer;
use super::camera::Camera;
use super::math::{Color, Vec3};
use super::scene::Scene;

/// Render configuration derived from quality profile.
#[derive(Debug, Clone)]
pub struct RenderProfile {
    pub max_bounces: u32,
}

/// Render one full sample pass in parallel and merge into the accumulation buffer.
/// Each row is rendered on a separate thread with its own RNG.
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

    // Flat buffer: each thread writes to its own row slice — no contention.
    let mut pixel_colors = vec![Color::BLACK; (width * height) as usize];

    pixel_colors
        .par_chunks_mut(width as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let mut rng = if deterministic {
                ChaCha8Rng::seed_from_u64(y as u64 * 100_003 + sample_index as u64 * 1_000_000_007)
            } else {
                ChaCha8Rng::from_rng(rand::thread_rng()).unwrap()
            };

            for x in 0..width {
                let jitter_x: f32 = rng.gen();
                let jitter_y: f32 = rng.gen();
                let ray = camera.get_ray(x, y as u32, width, height, jitter_x, jitter_y, &mut rng);
                row[x as usize] = trace_ray(scene, &ray, max_bounces, &mut rng);
            }
        });

    // Merge into accumulation buffer (single-threaded — fast memcpy-level work)
    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize;
            accumulation.add_sample(x, y, pixel_colors[idx]);
        }
    }
    accumulation.increment_sample_count();
}

/// Trace a single ray through the scene, accumulating color through bounces.
fn trace_ray<R: Rng>(scene: &Scene, ray: &super::math::Ray, max_bounces: u32, rng: &mut R) -> Color {
    let mut current_ray = *ray;
    let mut accumulated_light = Color::BLACK;
    let mut throughput = Color::WHITE;

    for _bounce in 0..=max_bounces {
        if let Some(hit) = scene.hit(&current_ray, 0.001, f32::MAX) {
            let material = &scene.materials[hit.material_index];

            let emitted = material.emitted();
            accumulated_light += throughput * emitted;

            if let Some(scatter) = material.scatter(&current_ray, &hit, rng) {
                throughput = throughput * scatter.attenuation;
                current_ray = scatter.scattered_ray;
            } else {
                break;
            }
        } else {
            accumulated_light += throughput * sky_color(&current_ray);
            break;
        }
    }

    accumulated_light
}

/// Simple gradient sky. Blue to white based on ray Y direction.
fn sky_color(ray: &super::math::Ray) -> Color {
    let unit_dir = ray.direction.normalized();
    let t = 0.5 * (unit_dir.y + 1.0);
    Vec3::lerp(Color::WHITE, Color::rgb(0.5, 0.7, 1.0), t)
}
