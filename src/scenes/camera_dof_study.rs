use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene, SceneBuilder};
use crate::core::texture::Texture;

pub fn create() -> Scene {
    let mut b = SceneBuilder::new("Camera & DOF Study");

    let ground = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.45, 0.45, 0.45)),
    });
    let near_red = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.9, 0.2, 0.2)),
    });
    let mid_green = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.2, 0.8, 0.2)),
        roughness: 0.15,
    });
    let mid_mirror = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.8, 0.8, 0.9)),
    });
    let far_blue = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.3, 0.3, 0.9)),
    });
    let far_gold = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.9, 0.7, 0.2)),
        roughness: 0.3,
    });
    let overhead_light = b.add_material(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.9),
        intensity: 3.0,
    });
    let accent_pink = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.4, 0.7)),
    });
    let accent_mirror = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });

    b.add_sphere(Vec3::new(0.0, -1000.0, 0.0), 1000.0, ground)
        .add_sphere(Vec3::new(-1.5, 0.5, 2.0), 0.5, near_red)
        .add_sphere(Vec3::new(0.0, 0.7, 0.0), 0.7, mid_green)
        .add_sphere(Vec3::new(1.5, 0.6, -2.0), 0.6, mid_mirror)
        .add_sphere(Vec3::new(-0.5, 0.8, -5.0), 0.8, far_blue)
        .add_sphere(Vec3::new(1.0, 1.0, -8.0), 1.0, far_gold)
        .add_sphere(Vec3::new(0.0, 6.0, -2.0), 2.0, overhead_light)
        .add_sphere(Vec3::new(2.5, 0.3, 1.0), 0.3, accent_pink)
        .add_sphere(Vec3::new(-2.0, 0.4, -1.0), 0.4, accent_mirror)
        .add_camera(CameraPreset {
            name: "Focus Near",
            position: Vec3::new(0.0, 2.0, 6.0),
            target: Vec3::new(0.0, 0.5, 2.0),
            vfov_degrees: 40.0,
            focus_distance: 4.5,
        })
        .add_camera(CameraPreset {
            name: "Focus Mid",
            position: Vec3::new(0.0, 2.0, 6.0),
            target: Vec3::new(0.0, 0.7, 0.0),
            vfov_degrees: 40.0,
            focus_distance: 6.5,
        })
        .add_camera(CameraPreset {
            name: "Focus Far",
            position: Vec3::new(0.0, 2.0, 6.0),
            target: Vec3::new(0.0, 0.8, -5.0),
            vfov_degrees: 40.0,
            focus_distance: 11.0,
        })
        .add_camera(CameraPreset {
            name: "Side Perspective",
            position: Vec3::new(5.0, 1.5, 2.0),
            target: Vec3::new(0.0, 0.7, -2.0),
            vfov_degrees: 45.0,
            focus_distance: 6.0,
        });

    b.build()
}
