use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene, SceneBuilder};
use crate::core::texture::Texture;

pub fn create() -> Scene {
    let mut b = SceneBuilder::new("Materials & Lighting Showcase");

    let ground = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.5, 0.5, 0.5)),
    });
    let red_diffuse = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
    });
    let mirror = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.9, 0.9, 0.9)),
    });
    let blue_glossy = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.3, 0.3, 0.8)),
        roughness: 0.3,
    });
    let warm_light = b.add_material(Material::Emissive {
        color: Color::rgb(1.0, 0.9, 0.7),
        intensity: 5.0,
    });
    let green_glossy = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.2, 0.7, 0.3)),
        roughness: 0.15,
    });
    let yellow_diffuse = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.9, 0.8, 0.2)),
    });
    let gold_mirror = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(1.0, 0.8, 0.6)),
    });

    b.add_sphere(Vec3::new(0.0, -1000.0, 0.0), 1000.0, ground)
        .add_sphere(Vec3::new(0.0, 1.0, 0.0), 1.0, red_diffuse)
        .add_sphere(Vec3::new(-2.5, 1.0, 0.0), 1.0, mirror)
        .add_sphere(Vec3::new(2.5, 1.0, 0.0), 1.0, blue_glossy)
        .add_sphere(Vec3::new(0.0, 4.0, -2.0), 1.0, warm_light)
        .add_sphere(Vec3::new(-1.0, 0.4, 2.0), 0.4, green_glossy)
        .add_sphere(Vec3::new(1.2, 0.35, 1.8), 0.35, yellow_diffuse)
        .add_sphere(Vec3::new(0.5, 0.25, 3.0), 0.25, gold_mirror)
        .add_camera(CameraPreset {
            name: "Front Overview",
            position: Vec3::new(0.0, 2.5, 8.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            vfov_degrees: 40.0,
            focus_distance: 8.0,
        })
        .add_camera(CameraPreset {
            name: "Low Angle",
            position: Vec3::new(3.0, 0.5, 5.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 5.5,
        })
        .add_camera(CameraPreset {
            name: "Close Up",
            position: Vec3::new(-1.5, 1.5, 3.5),
            target: Vec3::new(0.0, 1.0, 0.0),
            vfov_degrees: 35.0,
            focus_distance: 4.0,
        });

    b.build()
}
