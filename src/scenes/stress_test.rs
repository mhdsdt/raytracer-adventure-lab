use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene, SceneBuilder};
use crate::core::texture::Texture;

pub fn create() -> Scene {
    let mut rng = ChaCha8Rng::seed_from_u64(12345);
    let mut b = SceneBuilder::new("Stress Test (300+ objects)");

    let ground = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.5, 0.5, 0.5)),
    });
    b.add_sphere(Vec3::new(0.0, -1000.0, 0.0), 1000.0, ground);

    for gx in -8..=8 {
        for gz in -8..=8 {
            let x = gx as f32 + 0.7 * rng.gen::<f32>();
            let z = gz as f32 + 0.7 * rng.gen::<f32>();
            let radius = 0.15 + rng.gen::<f32>() * 0.15;

            if x.abs() < 1.5 && z.abs() < 1.5 {
                continue;
            }

            let mat_roll: f32 = rng.gen();
            let mat = if mat_roll < 0.5 {
                Material::Diffuse {
                    albedo: Texture::solid(Color::rgb(
                        rng.gen::<f32>() * 0.8 + 0.1,
                        rng.gen::<f32>() * 0.8 + 0.1,
                        rng.gen::<f32>() * 0.8 + 0.1,
                    )),
                }
            } else if mat_roll < 0.8 {
                Material::Glossy {
                    albedo: Texture::solid(Color::rgb(
                        rng.gen::<f32>() * 0.5 + 0.5,
                        rng.gen::<f32>() * 0.5 + 0.5,
                        rng.gen::<f32>() * 0.5 + 0.5,
                    )),
                    roughness: rng.gen::<f32>() * 0.4,
                }
            } else {
                Material::Specular {
                    albedo: Texture::solid(Color::rgb(
                        rng.gen::<f32>() * 0.3 + 0.7,
                        rng.gen::<f32>() * 0.3 + 0.7,
                        rng.gen::<f32>() * 0.3 + 0.7,
                    )),
                }
            };
            let mat_id = b.add_material(mat);
            b.add_sphere(Vec3::new(x, radius, z), radius, mat_id);
        }
    }

    let hero_mirror = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    let hero_red = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
    });
    let hero_blue = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.2, 0.3, 0.8)),
        roughness: 0.15,
    });
    b.add_sphere(Vec3::new(0.0, 1.0, 0.0), 1.0, hero_mirror)
        .add_sphere(Vec3::new(-2.5, 0.7, 0.0), 0.7, hero_red)
        .add_sphere(Vec3::new(2.5, 0.8, 0.0), 0.8, hero_blue);

    for _ in 0..30 {
        let cx = rng.gen_range(-7.0..7.0_f32);
        let cz = rng.gen_range(-7.0..7.0_f32);
        let size = rng.gen_range(0.2..0.6_f32);
        let mat = b.add_material(Material::Diffuse {
            albedo: Texture::solid(Color::rgb(
                rng.gen::<f32>() * 0.7 + 0.2,
                rng.gen::<f32>() * 0.7 + 0.2,
                rng.gen::<f32>() * 0.7 + 0.2,
            )),
        });
        b.add_triangle(
            Vec3::new(cx - size * 0.5, 0.01, cz - size * 0.3),
            Vec3::new(cx + size * 0.5, 0.01, cz - size * 0.3),
            Vec3::new(cx, size * 1.5, cz + size * 0.3),
            mat,
        );
    }

    let warm_light = b.add_material(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.85),
        intensity: 5.0,
    });
    let cool_light = b.add_material(Material::Emissive {
        color: Color::rgb(0.8, 0.9, 1.0),
        intensity: 3.0,
    });
    b.add_sphere(Vec3::new(0.0, 8.0, -3.0), 2.0, warm_light)
        .add_sphere(Vec3::new(5.0, 6.0, 5.0), 1.5, cool_light)
        .add_camera(CameraPreset {
            name: "Overview",
            position: Vec3::new(0.0, 5.0, 12.0),
            target: Vec3::new(0.0, 0.5, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 12.0,
        })
        .add_camera(CameraPreset {
            name: "Ground Level",
            position: Vec3::new(8.0, 0.8, 8.0),
            target: Vec3::new(0.0, 0.5, 0.0),
            vfov_degrees: 55.0,
            focus_distance: 10.0,
        });

    b.build()
}
