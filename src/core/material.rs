use std::f32::consts::PI;

use rand::Rng;

use super::geometry::HitRecord;
use super::math::{Color, Ray, Vec3};
use super::sampling;
use super::texture::Texture;

pub const RAY_ORIGIN_BIAS: f32 = 1e-4;

#[derive(Debug, Clone)]
pub enum Material {
    Diffuse { albedo: Texture },
    Specular { albedo: Texture },
    Glossy { albedo: Texture, roughness: f32 },
    Emissive { color: Color, intensity: f32 },
    Dielectric { ior: f32, tint: Color },
}

pub struct ScatterResult {
    pub scattered_ray: Ray,
    pub attenuation: Color,
    pub pdf: f32,
    pub is_delta: bool,
}

impl Material {
    pub fn emitted(&self) -> Color {
        match self {
            Material::Emissive { color, intensity } => *color * *intensity,
            _ => Color::BLACK,
        }
    }

    pub fn supports_nee(&self) -> bool {
        matches!(self, Material::Diffuse { .. } | Material::Glossy { .. })
    }

    pub fn eval_brdf_and_pdf(&self, ray_in: &Ray, hit: &HitRecord, out_dir: Vec3) -> (Color, f32) {
        let ndotl = hit.normal.dot(out_dir);
        if ndotl <= 1e-5 {
            return (Color::BLACK, 0.0);
        }

        match self {
            Material::Diffuse { albedo } => {
                let color = albedo.evaluate(hit.point);
                let pdf = ndotl / PI;
                (color * pdf, pdf)
            }
            Material::Glossy { albedo, roughness } => {
                let v = (-ray_in.direction).normalized();
                let color = albedo.evaluate(hit.point);
                sampling::eval_ggx_brdf_and_pdf(color, *roughness, hit.normal, v, out_dir)
            }
            _ => (Color::BLACK, 0.0),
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
                let scatter_dir = sampling::sample_cosine_hemisphere(hit.normal, rng);
                let ndotl = hit.normal.dot(scatter_dir).max(1e-6);
                Some(ScatterResult {
                    scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, scatter_dir),
                    attenuation: albedo.evaluate(hit.point),
                    pdf: ndotl / PI,
                    is_delta: false,
                })
            }
            Material::Specular { albedo } => {
                let reflected = ray.direction.normalized().reflect(hit.normal);
                (reflected.dot(hit.normal) > 0.0).then(|| ScatterResult {
                    scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, reflected),
                    attenuation: albedo.evaluate(hit.point),
                    pdf: 1.0,
                    is_delta: true,
                })
            }
            Material::Glossy { albedo, roughness } => {
                scatter_glossy(ray, hit, albedo, *roughness, rng)
            }
            Material::Emissive { .. } => None,
            Material::Dielectric { ior, tint } => scatter_dielectric(ray, hit, *ior, *tint, rng),
        }
    }
}

fn scatter_glossy<R: Rng>(
    ray: &Ray,
    hit: &HitRecord,
    albedo: &Texture,
    roughness: f32,
    rng: &mut R,
) -> Option<ScatterResult> {
    let v = (-ray.direction).normalized();
    let ndotv = hit.normal.dot(v);
    if ndotv <= 1e-4 {
        return None;
    }
    let alpha = sampling::ggx_alpha(roughness);
    let (t, b, n) = sampling::make_onb(hit.normal);
    let ve = sampling::world_to_local(v, t, b, n);
    let h_local = sampling::sample_ggx_vndf(ve, alpha, rng);
    let h = sampling::local_to_world(h_local, t, b, n).normalized();
    let l = (-v).reflect(h).normalized();
    let ndotl = hit.normal.dot(l);
    if ndotl <= 1e-4 {
        return None;
    }

    let ndoth = hit.normal.dot(h).max(0.0);
    let vdoth = v.dot(h).max(0.0);
    let f = sampling::fresnel_schlick_metal(albedo.evaluate(hit.point), vdoth);
    let lv = sampling::smith_lambda(ndotv, alpha);
    let ll = sampling::smith_lambda(ndotl, alpha);
    let g1_v = 1.0 / (1.0 + lv);
    let weight_g = (1.0 + lv) / (1.0 + lv + ll);
    let d = sampling::ggx_ndf(ndoth, alpha);

    Some(ScatterResult {
        scattered_ray: Ray::new(hit.point + hit.normal * RAY_ORIGIN_BIAS, l),
        attenuation: f * weight_g,
        pdf: g1_v * d / (4.0 * ndotv),
        is_delta: false,
    })
}

fn scatter_dielectric<R: Rng>(
    ray: &Ray,
    hit: &HitRecord,
    ior: f32,
    tint: Color,
    rng: &mut R,
) -> Option<ScatterResult> {
    let unit_dir = ray.direction.normalized();
    let refraction_ratio = if hit.front_face { 1.0 / ior } else { ior };

    let cos_theta = (-unit_dir).dot(hit.normal).min(1.0);
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let cannot_refract = refraction_ratio * sin_theta > 1.0;
    let reflectance = schlick(cos_theta, refraction_ratio);

    let direction = if cannot_refract || reflectance > rng.gen::<f32>() {
        unit_dir.reflect(hit.normal)
    } else {
        refract(unit_dir, hit.normal, refraction_ratio)
    }
    .normalized();

    let bias = if direction.dot(hit.normal) > 0.0 {
        hit.normal * RAY_ORIGIN_BIAS
    } else {
        -hit.normal * RAY_ORIGIN_BIAS
    };

    Some(ScatterResult {
        scattered_ray: Ray::new(hit.point + bias, direction),
        attenuation: tint,
        pdf: 1.0,
        is_delta: true,
    })
}

fn schlick(cosine: f32, refraction_ratio: f32) -> f32 {
    let r0 = ((1.0 - refraction_ratio) / (1.0 + refraction_ratio)).powi(2);
    r0 + (1.0 - r0) * (1.0 - cosine).powi(5)
}

fn refract(uv: Vec3, n: Vec3, etai_over_etat: f32) -> Vec3 {
    let cos_theta = (-uv).dot(n).min(1.0);
    let r_out_perp = (uv + n * cos_theta) * etai_over_etat;
    let r_out_parallel = n * -(1.0 - r_out_perp.length_squared()).abs().sqrt();
    r_out_perp + r_out_parallel
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    fn sample_hit(front_face: bool) -> HitRecord {
        HitRecord {
            point: Vec3::ZERO,
            normal: Vec3::UP,
            t: 1.0,
            front_face,
            material_index: 0,
            object_index: 0,
        }
    }

    #[test]
    fn specular_glossy_emissive_and_tir_behavior() {
        let mut rng = ChaCha8Rng::seed_from_u64(9);
        let ray = Ray::new(
            Vec3::new(-1.0, 1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0).normalized(),
        );
        let hit = sample_hit(true);

        let mirror = Material::Specular {
            albedo: Texture::solid(Color::WHITE),
        };
        let s = mirror.scatter(&ray, &hit, &mut rng).unwrap();
        assert!(s.is_delta);
        assert!(
            (s.scattered_ray.direction - Vec3::new(1.0, 1.0, 0.0).normalized()).length() < 1e-5
        );

        let glossy = Material::Glossy {
            albedo: Texture::solid(Color::rgb(0.8, 0.7, 0.3)),
            roughness: 0.2,
        };
        let gs = glossy.scatter(&ray, &hit, &mut rng).unwrap();
        assert!(!gs.is_delta && gs.pdf > 0.0);
        assert!(
            gs.attenuation.r() <= 1.0 && gs.attenuation.g() <= 1.0 && gs.attenuation.b() <= 1.0
        );

        let light = Material::Emissive {
            color: Color::rgb(1.0, 0.5, 0.25),
            intensity: 4.0,
        };
        assert_eq!(light.emitted(), Color::rgb(4.0, 2.0, 1.0));
        assert!(light.scatter(&ray, &hit, &mut rng).is_none());

        // Steep internal ray inside glass (ior 1.5) must undergo total internal reflection
        let glass = Material::Dielectric {
            ior: 1.5,
            tint: Color::WHITE,
        };
        let tir_ray = Ray::new(
            Vec3::new(-10.0, 1.0, 0.0),
            Vec3::new(0.95, -0.31225, 0.0).normalized(),
        );
        let back_hit = sample_hit(false);
        let tir = glass.scatter(&tir_ray, &back_hit, &mut rng).unwrap();
        assert!(tir.scattered_ray.direction.y > 0.0);
        assert!(tir.scattered_ray.origin.y > 0.0);
    }
}
