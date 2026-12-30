use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::mesh::MeshData;
use crate::core::scene::{CameraPreset, Scene, SceneBuilder};
use crate::core::texture::Texture;

const TEAPOT_OBJ_PATH: &str = "assets/models/teapot.obj";

pub fn create() -> Scene {
    let mut b = SceneBuilder::new("Model Showcase");

    let ground = b.add_material(Material::Diffuse {
        albedo: Texture::checker(Color::rgb(0.9, 0.9, 0.9), Color::rgb(0.3, 0.3, 0.3), 1.5),
    });
    let red_teapot = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.85, 0.15, 0.15)),
    });
    let silver_teapot = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.92, 0.93, 0.96)),
        roughness: 0.06,
    });
    let glass_teapot = b.add_material(Material::Dielectric {
        ior: 1.5,
        tint: Color::rgb(0.95, 0.97, 1.0),
    });
    let gold_sphere = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.92, 0.76, 0.32)),
        roughness: 0.12,
    });
    let mirror_sphere = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    let accent_light = b.add_material(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.9),
        intensity: 6.0,
    });

    b.add_sphere(Vec3::new(0.0, -1000.0, 0.0), 1000.0, ground);

    match MeshData::load_obj(TEAPOT_OBJ_PATH) {
        Ok(teapot) => {
            b.add_mesh_instance(&teapot, red_teapot, Vec3::new(0.0, 0.0, 0.0), 0.48, -20.0)
                .add_mesh_instance(
                    &teapot,
                    silver_teapot,
                    Vec3::new(-3.45, 0.0, -0.35),
                    0.45,
                    25.0,
                )
                .add_mesh_instance(
                    &teapot,
                    glass_teapot,
                    Vec3::new(3.45, 0.0, -0.35),
                    0.45,
                    -30.0,
                );
        }
        Err(e) => eprintln!("Warning: Could not load '{}': {}", TEAPOT_OBJ_PATH, e),
    }

    b.add_sphere(Vec3::new(-1.7, 0.4, 2.2), 0.4, gold_sphere)
        .add_sphere(Vec3::new(1.7, 0.4, 2.2), 0.4, mirror_sphere)
        .add_sphere(Vec3::new(3.5, 5.5, -2.5), 0.8, accent_light)
        .add_camera(CameraPreset {
            name: "Overview",
            position: Vec3::new(0.0, 1.85, 8.6),
            target: Vec3::new(0.0, 0.85, -0.1),
            vfov_degrees: 40.0,
            focus_distance: 8.7,
        })
        .add_camera(CameraPreset {
            name: "Close Up",
            position: Vec3::new(-1.8, 1.6, 4.4),
            target: Vec3::new(0.0, 0.65, 0.0),
            vfov_degrees: 38.0,
            focus_distance: 4.8,
        })
        .add_camera(CameraPreset {
            name: "Side Angle",
            position: Vec3::new(6.8, 2.4, 5.2),
            target: Vec3::new(0.0, 0.65, -0.1),
            vfov_degrees: 40.0,
            focus_distance: 8.6,
        })
        .env_rotation(75.0_f32.to_radians())
        .exposure(0.95);

    if let Some(env) = super::load_default_env_map() {
        b.env_map(env);
    }

    b.build()
}
