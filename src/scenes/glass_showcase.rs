use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene, SceneBuilder};
use crate::core::texture::Texture;

pub fn create() -> Scene {
    let mut b = SceneBuilder::new("Glass Showcase");

    let ground = b.add_material(Material::Diffuse {
        albedo: Texture::checker(Color::rgb(0.9, 0.9, 0.9), Color::rgb(0.3, 0.3, 0.3), 2.0),
    });
    let clear_glass = b.add_material(Material::Dielectric {
        ior: 1.5,
        tint: Color::WHITE,
    });
    let blue_glass = b.add_material(Material::Dielectric {
        ior: 1.5,
        tint: Color::rgb(0.8, 0.85, 1.0),
    });
    let green_glass = b.add_material(Material::Dielectric {
        ior: 1.7,
        tint: Color::rgb(0.85, 1.0, 0.85),
    });
    let amber_glass = b.add_material(Material::Dielectric {
        ior: 1.45,
        tint: Color::rgb(1.0, 0.9, 0.7),
    });
    let red_diffuse = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.85, 0.15, 0.15)),
    });
    let mirror = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    let gold = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.9, 0.75, 0.3)),
        roughness: 0.1,
    });
    let accent_light = b.add_material(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.9),
        intensity: 8.0,
    });

    b.add_sphere(Vec3::new(0.0, -1000.0, 0.0), 1000.0, ground)
        .add_sphere(Vec3::new(0.0, 1.0, 0.0), 1.0, clear_glass)
        .add_sphere(Vec3::new(-2.5, 0.8, 0.5), 0.8, blue_glass)
        .add_sphere(Vec3::new(2.5, 0.8, 0.5), 0.8, green_glass)
        .add_sphere(Vec3::new(0.8, 0.4, 2.5), 0.4, amber_glass)
        .add_sphere(Vec3::new(-1.0, 0.5, -1.5), 0.5, red_diffuse)
        .add_sphere(Vec3::new(1.2, 0.5, -1.5), 0.5, mirror)
        .add_sphere(Vec3::new(-0.7, 0.35, 2.8), 0.35, gold)
        .add_sphere(Vec3::new(3.0, 5.5, -2.0), 0.5, accent_light)
        .add_camera(CameraPreset {
            name: "Front Overview",
            position: Vec3::new(0.0, 1.85, 6.8),
            target: Vec3::new(0.0, 0.95, 0.0),
            vfov_degrees: 42.0,
            focus_distance: 6.9,
        })
        .add_camera(CameraPreset {
            name: "Close Up Glass",
            position: Vec3::new(-1.5, 1.2, 3.5),
            target: Vec3::new(0.0, 0.8, 0.0),
            vfov_degrees: 35.0,
            focus_distance: 4.0,
        })
        .add_camera(CameraPreset {
            name: "Low Angle",
            position: Vec3::new(3.0, 0.5, 4.0),
            target: Vec3::new(0.0, 0.8, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 5.0,
        })
        .env_rotation(75.0_f32.to_radians())
        .exposure(0.95);

    if let Some(env) = super::load_default_env_map() {
        b.env_map(env);
    }

    b.build()
}
