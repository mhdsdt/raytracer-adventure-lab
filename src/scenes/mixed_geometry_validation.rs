use crate::core::geometry::{SceneObject, Sphere, Triangle};
use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene};
use crate::core::texture::Texture;

/// Scene 2: Mixed Geometry Validation
/// Proves triangle support with clearly visible triangles alongside spheres.
pub fn create() -> Scene {
    let mut materials = Vec::new();
    let mut objects = Vec::new();

    // 0: Ground
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.4, 0.4, 0.4)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, -1000.0, 0.0),
        1000.0,
        0,
    )));

    // === TRIANGLES (front and center, impossible to miss) ===

    // 1: Large upright blue triangle — front-facing, tilted toward camera
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.15, 0.35, 0.9)),
    });
    objects.push(SceneObject::Triangle(Triangle::new(
        Vec3::new(-1.5, 0.0, 1.0),
        Vec3::new(1.5, 0.0, 1.0),
        Vec3::new(0.0, 3.0, 0.0),
        1,
    )));

    // 2: Green glossy triangle — angled wall to the right
    materials.push(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.2, 0.8, 0.2)),
        roughness: 0.1,
    });
    objects.push(SceneObject::Triangle(Triangle::new(
        Vec3::new(2.0, 0.0, 2.0),
        Vec3::new(4.0, 0.0, 0.0),
        Vec3::new(3.0, 2.5, 1.0),
        2,
    )));

    // 3: Orange diffuse triangle — angled wall to the left
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.9, 0.5, 0.1)),
    });
    objects.push(SceneObject::Triangle(Triangle::new(
        Vec3::new(-4.0, 0.0, 0.0),
        Vec3::new(-2.0, 0.0, 2.0),
        Vec3::new(-3.0, 2.5, 1.0),
        3,
    )));

    // 4: Specular triangle — reflective floor panel in front
    materials.push(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.85, 0.85, 0.85)),
    });
    objects.push(SceneObject::Triangle(Triangle::new(
        Vec3::new(-2.5, 0.01, 2.5),
        Vec3::new(2.5, 0.01, 2.5),
        Vec3::new(0.0, 0.01, 4.5),
        4,
    )));

    // === SPHERES (for comparison) ===

    // 5: Diffuse red sphere
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(-1.8, 0.6, 3.0),
        0.6,
        5,
    )));

    // 6: Glossy purple sphere
    materials.push(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.6, 0.3, 0.8)),
        roughness: 0.2,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(1.8, 0.6, 3.0),
        0.6,
        6,
    )));

    // 7: Specular sphere (mirror) sitting near the blue triangle
    materials.push(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, 0.4, 2.5),
        0.4,
        7,
    )));

    // 8: Emissive light sphere
    materials.push(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.85),
        intensity: 5.0,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, 6.0, -2.0),
        1.5,
        8,
    )));

    let camera_presets = vec![
        CameraPreset {
            name: "Front View",
            position: Vec3::new(0.0, 3.0, 8.0),
            target: Vec3::new(0.0, 1.2, 0.0),
            vfov_degrees: 45.0,
            focus_distance: 8.0,
        },
        CameraPreset {
            name: "Side Angle",
            position: Vec3::new(6.0, 2.5, 5.0),
            target: Vec3::new(0.0, 1.0, 1.0),
            vfov_degrees: 45.0,
            focus_distance: 7.0,
        },
        CameraPreset {
            name: "Low Close",
            position: Vec3::new(0.0, 1.0, 5.5),
            target: Vec3::new(0.0, 1.5, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 5.0,
        },
    ];

    Scene::new(
        "mixed_geometry",
        "Mixed Geometry Validation",
        objects,
        materials,
        camera_presets,
    )
}
