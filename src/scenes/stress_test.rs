use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::core::geometry::{SceneObject, Sphere, Triangle};
use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene};
use crate::core::texture::Texture;

/// Scene 4: Stress Test (200+ objects)
/// Procedurally generated scene to benchmark BVH acceleration.
pub fn create() -> Scene {
    let mut rng = ChaCha8Rng::seed_from_u64(12345);
    let mut materials = Vec::new();
    let mut objects = Vec::new();

    // 0: Ground
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.5, 0.5, 0.5)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, -1000.0, 0.0),
        1000.0,
        0,
    )));

    // Generate ~180 small random spheres in a grid area
    let grid_range = -8..=8;
    for gx in grid_range.clone() {
        for gz in grid_range.clone() {
            let x = gx as f32 + 0.7 * rng.gen::<f32>();
            let z = gz as f32 + 0.7 * rng.gen::<f32>();
            let radius = 0.15 + rng.gen::<f32>() * 0.15;
            let y = radius;

            // Skip objects too close to center (reserved for hero objects)
            if x.abs() < 1.5 && z.abs() < 1.5 {
                continue;
            }

            let mat_idx = materials.len();
            let mat_roll: f32 = rng.gen();
            if mat_roll < 0.5 {
                materials.push(Material::Diffuse {
                    albedo: Texture::solid(Color::rgb(
                        rng.gen::<f32>() * 0.8 + 0.1,
                        rng.gen::<f32>() * 0.8 + 0.1,
                        rng.gen::<f32>() * 0.8 + 0.1,
                    )),
                });
            } else if mat_roll < 0.8 {
                materials.push(Material::Glossy {
                    albedo: Texture::solid(Color::rgb(
                        rng.gen::<f32>() * 0.5 + 0.5,
                        rng.gen::<f32>() * 0.5 + 0.5,
                        rng.gen::<f32>() * 0.5 + 0.5,
                    )),
                    roughness: rng.gen::<f32>() * 0.4,
                });
            } else {
                materials.push(Material::Specular {
                    albedo: Texture::solid(Color::rgb(
                        rng.gen::<f32>() * 0.3 + 0.7,
                        rng.gen::<f32>() * 0.3 + 0.7,
                        rng.gen::<f32>() * 0.3 + 0.7,
                    )),
                });
            }

            objects.push(SceneObject::Sphere(Sphere::new(
                Vec3::new(x, y, z),
                radius,
                mat_idx,
            )));
        }
    }

    // 3 hero spheres in the center
    let hero_mat = materials.len();
    materials.push(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, 1.0, 0.0),
        1.0,
        hero_mat,
    )));

    let hero_mat2 = materials.len();
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(-2.5, 0.7, 0.0),
        0.7,
        hero_mat2,
    )));

    let hero_mat3 = materials.len();
    materials.push(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.2, 0.3, 0.8)),
        roughness: 0.15,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(2.5, 0.8, 0.0),
        0.8,
        hero_mat3,
    )));

    // Scatter 30 random triangles as ground decorations
    for _ in 0..30 {
        let cx = rng.gen_range(-7.0..7.0_f32);
        let cz = rng.gen_range(-7.0..7.0_f32);
        let size = rng.gen_range(0.2..0.6_f32);

        let mat_idx = materials.len();
        materials.push(Material::Diffuse {
            albedo: Texture::solid(Color::rgb(
                rng.gen::<f32>() * 0.7 + 0.2,
                rng.gen::<f32>() * 0.7 + 0.2,
                rng.gen::<f32>() * 0.7 + 0.2,
            )),
        });

        objects.push(SceneObject::Triangle(Triangle::new(
            Vec3::new(cx - size * 0.5, 0.01, cz - size * 0.3),
            Vec3::new(cx + size * 0.5, 0.01, cz - size * 0.3),
            Vec3::new(cx, size * 1.5, cz + size * 0.3),
            mat_idx,
        )));
    }

    // Emissive lights
    let light_mat = materials.len();
    materials.push(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.85),
        intensity: 5.0,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, 8.0, -3.0),
        2.0,
        light_mat,
    )));

    let light_mat2 = materials.len();
    materials.push(Material::Emissive {
        color: Color::rgb(0.8, 0.9, 1.0),
        intensity: 3.0,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(5.0, 6.0, 5.0),
        1.5,
        light_mat2,
    )));

    let camera_presets = vec![
        CameraPreset {
            name: "Overview",
            position: Vec3::new(0.0, 5.0, 12.0),
            target: Vec3::new(0.0, 0.5, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 12.0,
        },
        CameraPreset {
            name: "Ground Level",
            position: Vec3::new(8.0, 0.8, 8.0),
            target: Vec3::new(0.0, 0.5, 0.0),
            vfov_degrees: 55.0,
            focus_distance: 10.0,
        },
    ];

    Scene::new(
        "stress_test",
        "Stress Test (200+ objects)",
        objects,
        materials,
        camera_presets,
    )
}
