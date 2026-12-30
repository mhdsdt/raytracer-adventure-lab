use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;

use super::buffer::AccumulationBuffer;
use super::camera::Camera;
use super::geometry::HitRecord;
use super::material::{Material, RAY_ORIGIN_BIAS};
use super::math::{Color, Ray, Vec3};
use super::sampling;
use super::scene::Scene;

#[derive(Debug, Clone, Copy)]
pub struct RenderProfile {
    pub max_bounces: u32,
}

const MIN_BOUNCES_BEFORE_RR: u32 = 2;
const FIREFLY_CLAMP: f32 = 20.0;
const SHADOW_EPSILON: f32 = 0.001;

struct NeeProbabilities {
    has_lights: bool,
    has_env: bool,
    pick_light: f32,
    pick_env: f32,
}

impl NeeProbabilities {
    fn from_scene(scene: &Scene) -> Self {
        let has_lights = !scene.lights.is_empty();
        let has_env = scene.env_map.is_some();
        let pick_light = match (has_lights, has_env) {
            (true, true) => 0.25,
            (true, false) => 1.0,
            _ => 0.0,
        };
        let pick_env = match (has_lights, has_env) {
            (true, true) => 0.75,
            (false, true) => 1.0,
            _ => 0.0,
        };
        NeeProbabilities {
            has_lights,
            has_env,
            pick_light,
            pick_env,
        }
    }
}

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

    accumulation
        .data_mut()
        .par_chunks_mut(width as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let mut rng = if deterministic {
                ChaCha8Rng::seed_from_u64(y as u64 * 100_003 + sample_index as u64 * 1_000_000_007)
            } else {
                ChaCha8Rng::from_rng(rand::thread_rng())
                    .unwrap_or_else(|_| ChaCha8Rng::seed_from_u64(y as u64))
            };

            for (x, pixel) in row.iter_mut().enumerate() {
                let jitter = [rng.gen(), rng.gen()];
                let ray = camera.get_ray([x as u32, y as u32], [width, height], jitter, &mut rng);
                *pixel += sanitize_and_clamp(trace_ray(scene, &ray, max_bounces, &mut rng));
            }
        });

    accumulation.increment_sample_count();
}

fn sanitize_and_clamp(color: Color) -> Color {
    let clean = |v: f32| {
        if v.is_finite() && v > 0.0 {
            v.min(FIREFLY_CLAMP)
        } else {
            0.0
        }
    };
    Color::rgb(clean(color.r()), clean(color.g()), clean(color.b()))
}

struct PrevBounce {
    was_delta: bool,
    bsdf_pdf: f32,
    origin: Vec3,
}

fn trace_ray<R: Rng>(scene: &Scene, ray: &Ray, max_bounces: u32, rng: &mut R) -> Color {
    let mut current_ray = *ray;
    let mut accumulated_light = Color::BLACK;
    let mut throughput = Color::WHITE;
    let mut prev = PrevBounce {
        was_delta: true,
        bsdf_pdf: 1.0,
        origin: ray.origin,
    };
    let probs = NeeProbabilities::from_scene(scene);

    for bounce in 0..=max_bounces {
        let Some(hit) = scene.hit(&current_ray, SHADOW_EPSILON, f32::MAX) else {
            accumulated_light +=
                eval_environment_miss(scene, &current_ray, throughput, &prev, probs.pick_env);
            break;
        };

        let material = &scene.materials[hit.material_index];
        accumulated_light +=
            eval_emissive_hit(scene, material, &hit, throughput, &prev, probs.pick_light);

        if material.supports_nee() && (probs.has_lights || probs.has_env) {
            accumulated_light += sample_direct_lighting(
                scene,
                material,
                &current_ray,
                &hit,
                throughput,
                &probs,
                rng,
            );
        }

        let Some(scatter) = material.scatter(&current_ray, &hit, rng) else {
            break;
        };

        throughput = throughput * scatter.attenuation;
        prev = PrevBounce {
            was_delta: scatter.is_delta,
            bsdf_pdf: scatter.pdf,
            origin: scatter.scattered_ray.origin,
        };

        if bounce >= MIN_BOUNCES_BEFORE_RR {
            let survival = throughput
                .r()
                .max(throughput.g())
                .max(throughput.b())
                .clamp(0.05, 0.95);
            if rng.gen::<f32>() > survival {
                break;
            }
            throughput = throughput / survival;
        }

        current_ray = scatter.scattered_ray;
    }

    accumulated_light
}

fn eval_emissive_hit(
    scene: &Scene,
    material: &Material,
    hit: &HitRecord,
    throughput: Color,
    prev: &PrevBounce,
    p_pick_light: f32,
) -> Color {
    let emitted = material.emitted();
    if emitted.r() <= 0.0 && emitted.g() <= 0.0 && emitted.b() <= 0.0 {
        return Color::BLACK;
    }

    let mis_weight = if prev.was_delta {
        1.0
    } else if let Some(light) = scene
        .lights
        .iter()
        .find(|l| l.object_index == hit.object_index)
    {
        let light_pdf = p_pick_light
            * sampling::sphere_solid_angle_pdf(prev.origin, light.center, light.radius)
            / scene.lights.len() as f32;
        sampling::power_heuristic(prev.bsdf_pdf, light_pdf)
    } else {
        1.0
    };
    throughput * emitted * mis_weight
}

fn sample_direct_lighting<R: Rng>(
    scene: &Scene,
    material: &Material,
    ray: &Ray,
    hit: &HitRecord,
    throughput: Color,
    probs: &NeeProbabilities,
    rng: &mut R,
) -> Color {
    let shadow_origin = hit.point + hit.normal * RAY_ORIGIN_BIAS;
    let sample_light = probs.has_lights && (!probs.has_env || rng.gen::<f32>() < probs.pick_light);

    if sample_light {
        let light_count = scene.lights.len();
        let light = &scene.lights[rng.gen_range(0..light_count)];
        let Some((light_dir, t_light, cone_pdf)) =
            sampling::sample_sphere_cone(shadow_origin, light.center, light.radius, rng)
        else {
            return Color::BLACK;
        };
        if hit.normal.dot(light_dir) <= 1e-5 || t_light <= 2.0 * SHADOW_EPSILON {
            return Color::BLACK;
        }
        let (brdf_cos, bsdf_pdf) = material.eval_brdf_and_pdf(ray, hit, light_dir);
        let light_pdf = probs.pick_light * cone_pdf / light_count as f32;
        if bsdf_pdf <= 0.0 || light_pdf <= 0.0 {
            return Color::BLACK;
        }
        let shadow_ray = Ray::new(shadow_origin, light_dir);
        if scene.hit_any(&shadow_ray, SHADOW_EPSILON, t_light - 2.0 * SHADOW_EPSILON) {
            return Color::BLACK;
        }
        let mis = sampling::power_heuristic(light_pdf, bsdf_pdf);
        return throughput * brdf_cos * light.emission * (mis / light_pdf);
    }

    let Some(ref env_map) = scene.env_map else {
        return Color::BLACK;
    };
    let (env_dir, env_radiance, alias_pdf) = env_map.sample_importance(scene.env_rotation, rng);
    let env_pdf = probs.pick_env * alias_pdf;
    if hit.normal.dot(env_dir) <= 1e-5 || env_pdf <= 0.0 {
        return Color::BLACK;
    }
    let (brdf_cos, bsdf_pdf) = material.eval_brdf_and_pdf(ray, hit, env_dir);
    if bsdf_pdf <= 0.0 {
        return Color::BLACK;
    }
    let shadow_ray = Ray::new(shadow_origin, env_dir);
    if scene.hit_any(&shadow_ray, SHADOW_EPSILON, f32::MAX) {
        return Color::BLACK;
    }
    let mis = sampling::power_heuristic(env_pdf, bsdf_pdf);
    throughput * brdf_cos * env_radiance * (mis / env_pdf)
}

fn eval_environment_miss(
    scene: &Scene,
    ray: &Ray,
    throughput: Color,
    prev: &PrevBounce,
    p_pick_env: f32,
) -> Color {
    let env_color = scene.sample_environment(ray);
    let mis_weight = if prev.was_delta {
        1.0
    } else if let Some(ref env_map) = scene.env_map {
        let env_pdf = p_pick_env * env_map.pdf(ray.direction, scene.env_rotation);
        sampling::power_heuristic(prev.bsdf_pdf, env_pdf)
    } else {
        1.0
    };
    throughput * env_color * mis_weight
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scene::{CameraPreset, SceneBuilder};
    use crate::core::texture::Texture;

    #[test]
    fn sanitize_and_clamp_filters_non_finite_and_caps_fireflies() {
        let out = sanitize_and_clamp(Color::rgb(f32::NAN, -5.0, 999.0));
        assert_eq!(out, Color::rgb(0.0, 0.0, FIREFLY_CLAMP));
    }

    #[test]
    fn deterministic_render_is_bit_identical() {
        let mut b = SceneBuilder::new("Tiny");
        let red = b.add_material(Material::Diffuse {
            albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
        });
        b.add_sphere(Vec3::ZERO, 1.0, red).add_camera(CameraPreset {
            name: "Front",
            position: Vec3::new(0.0, 0.0, 4.0),
            target: Vec3::ZERO,
            vfov_degrees: 45.0,
            focus_distance: 4.0,
        });
        let scene = b.build();
        let cam = scene.default_camera(32, 18, 0.0);
        let profile = RenderProfile { max_bounces: 4 };

        let mut acc1 = AccumulationBuffer::new(32, 18);
        let mut acc2 = AccumulationBuffer::new(32, 18);
        for s in 0..4 {
            render_sample_pass(&scene, &cam, &profile, &mut acc1, s, true);
            render_sample_pass(&scene, &cam, &profile, &mut acc2, s, true);
        }

        for y in 0..18 {
            for x in 0..32 {
                assert_eq!(acc1.get_averaged_color(x, y), acc2.get_averaged_color(x, y));
            }
        }
    }
}
