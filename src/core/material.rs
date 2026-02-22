use rand::Rng;

use super::geometry::HitRecord;
use super::math::{Color, Ray, Vec3};
use super::sampling;
use super::texture::Texture;

const RAY_ORIGIN_BIAS: f32 = 1e-4;

#[derive(Debug, Clone)]
pub enum Material {
    Diffuse {
        albedo: Texture,
    },
    Specular {
        albedo: Texture,
    },
    Glossy {
        albedo: Texture,
        roughness: f32,
    },
    Emissive {
        color: Color,
        intensity: f32,
    },
    Dielectric {
        ior: f32,
        tint: Color,
    },
}

pub struct ScatterResult {
    pub scattered_ray: Ray,
    pub attenuation: Color,
}

impl Material {
    pub fn emitted(&self) -> Color {
        match self {
            Material::Emissive { color, intensity } => *color * *intensity,
            _ => Color::BLACK,
        }
    }

    pub fn scatter<R: Rng>(
        &self,
        ray: &Ray,
        hit: &HitRecord,
        rng: &mut R,
    ) -> Option<ScatterResult> {
        match self {
            Material::Diffuse { albedo } => {
                let scatter_dir = sampling::random_hemisphere_direction(hit.normal, rng);
                Some(ScatterResult {
                    scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, scatter_dir),
                    attenuation: albedo.evaluate(hit.point),
                })
            }
            Material::Specular { albedo } => {
                let reflected = ray.direction.normalized().reflect(hit.normal);
                if reflected.dot(hit.normal) > 0.0 {
                    Some(ScatterResult {
                        scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, reflected),
                        attenuation: albedo.evaluate(hit.point),
                    })
                } else {
                    None
                }
            }
            Material::Glossy {
                albedo,
                roughness,
            } => {
                let reflected = ray.direction.normalized().reflect(hit.normal);
                let diffuse_dir = sampling::random_hemisphere_direction(hit.normal, rng);
                let scatter_dir = Vec3::lerp(reflected, diffuse_dir, *roughness).normalized();
                if scatter_dir.dot(hit.normal) > 0.0 {
                    Some(ScatterResult {
                        scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, scatter_dir),
                        attenuation: albedo.evaluate(hit.point),
                    })
                } else {
                    Some(ScatterResult {
                        scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, diffuse_dir),
                        attenuation: albedo.evaluate(hit.point),
                    })
                }
            }
            Material::Emissive { .. } => None,
            Material::Dielectric { ior, tint } => {
                scatter_dielectric(ray, hit, *ior, *tint, rng)
            }
        }
    }
}

/// Glass/dielectric scatter: Snell's law + Schlick Fresnel + total internal reflection.
fn scatter_dielectric<R: Rng>(
    ray: &Ray,
    hit: &HitRecord,
    ior: f32,
    tint: Color,
    rng: &mut R,
) -> Option<ScatterResult> {
    let unit_dir = ray.direction.normalized();

    // Refraction ratio: n1/n2
    let refraction_ratio = if hit.front_face { 1.0 / ior } else { ior };

    let cos_theta = (-unit_dir).dot(hit.normal).min(1.0);
    let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();

    // Total internal reflection check
    let cannot_refract = refraction_ratio * sin_theta > 1.0;

    // Schlick's approximation for Fresnel reflectance
    let reflectance = schlick(cos_theta, refraction_ratio);

    let direction = if cannot_refract || reflectance > rng.gen::<f32>() {
        // Reflect
        unit_dir.reflect(hit.normal)
    } else {
        // Refract using Snell's law
        refract(unit_dir, hit.normal, refraction_ratio)
    };

    // Bias the origin slightly along the direction to avoid self-intersection
    let bias = if direction.dot(hit.normal) > 0.0 {
        hit.normal * RAY_ORIGIN_BIAS
    } else {
        -hit.normal * RAY_ORIGIN_BIAS
    };

    Some(ScatterResult {
        scattered_ray: Ray::new(hit.point + bias, direction),
        attenuation: tint,
    })
}

/// Schlick's approximation for Fresnel reflectance.
fn schlick(cosine: f32, refraction_ratio: f32) -> f32 {
    let r0 = ((1.0 - refraction_ratio) / (1.0 + refraction_ratio)).powi(2);
    r0 + (1.0 - r0) * (1.0 - cosine).powi(5)
}

/// Snell's law refraction.
fn refract(uv: Vec3, n: Vec3, etai_over_etat: f32) -> Vec3 {
    let cos_theta = (-uv).dot(n).min(1.0);
    let r_out_perp = (uv + n * cos_theta) * etai_over_etat;
    let r_out_parallel = n * -(1.0 - r_out_perp.length_squared()).abs().sqrt();
    r_out_perp + r_out_parallel
}
