use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene, SceneBuilder};
use crate::core::texture::Texture;

pub fn create() -> Scene {
    let mut b = SceneBuilder::new("Mixed Geometry Validation");

    let ground = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.4, 0.4, 0.4)),
    });
    let blue_tri = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.15, 0.35, 0.9)),
    });
    let green_tri = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.2, 0.8, 0.2)),
        roughness: 0.1,
    });
    let orange_tri = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.9, 0.5, 0.1)),
    });
    let mirror_floor = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.85, 0.85, 0.85)),
    });
    let red_sphere = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
    });
    let purple_sphere = b.add_material(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.6, 0.3, 0.8)),
        roughness: 0.2,
    });
    let mirror_sphere = b.add_material(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    let overhead_light = b.add_material(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.85),
        intensity: 5.0,
    });

    b.add_sphere(Vec3::new(0.0, -1000.0, 0.0), 1000.0, ground)
        .add_triangle(
            Vec3::new(-1.5, 0.0, 1.0),
            Vec3::new(1.5, 0.0, 1.0),
            Vec3::new(0.0, 3.0, 0.0),
            blue_tri,
        )
        .add_triangle(
            Vec3::new(2.0, 0.0, 2.0),
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(3.0, 2.5, 1.0),
            green_tri,
        )
        .add_triangle(
            Vec3::new(-4.0, 0.0, 0.0),
            Vec3::new(-2.0, 0.0, 2.0),
            Vec3::new(-3.0, 2.5, 1.0),
            orange_tri,
        )
        .add_triangle(
            Vec3::new(-2.5, 0.01, 2.5),
            Vec3::new(2.5, 0.01, 2.5),
            Vec3::new(0.0, 0.01, 4.5),
            mirror_floor,
        )
        .add_sphere(Vec3::new(-1.8, 0.6, 3.0), 0.6, red_sphere)
        .add_sphere(Vec3::new(1.8, 0.6, 3.0), 0.6, purple_sphere)
        .add_sphere(Vec3::new(0.0, 0.4, 2.5), 0.4, mirror_sphere)
        .add_sphere(Vec3::new(0.0, 6.0, -2.0), 1.5, overhead_light)
        .add_camera(CameraPreset {
            name: "Front View",
            position: Vec3::new(0.0, 3.0, 8.0),
            target: Vec3::new(0.0, 1.2, 0.0),
            vfov_degrees: 45.0,
            focus_distance: 8.0,
        })
        .add_camera(CameraPreset {
            name: "Side Angle",
            position: Vec3::new(6.0, 2.5, 5.0),
            target: Vec3::new(0.0, 1.0, 1.0),
            vfov_degrees: 45.0,
            focus_distance: 7.0,
        })
        .add_camera(CameraPreset {
            name: "Low Close",
            position: Vec3::new(0.0, 1.0, 5.5),
            target: Vec3::new(0.0, 1.5, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 5.0,
        });

    b.build()
}
