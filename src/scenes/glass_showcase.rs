use std::sync::Arc;

use crate::core::environment::EnvironmentMap;
use crate::core::geometry::{SceneObject, Sphere};
use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::scene::{CameraPreset, Scene};
use crate::core::texture::Texture;

/// Scene 5: Glass Showcase
/// Demonstrates glass/dielectric materials with refraction, Fresnel, colored glass,
/// checker ground, and HDR environment map lighting.
pub fn create() -> Scene {
    let mut materials = Vec::new();
    let mut objects = Vec::new();

    // 0: Checker ground
    materials.push(Material::Diffuse {
        albedo: Texture::checker(
            Color::rgb(0.9, 0.9, 0.9),
            Color::rgb(0.3, 0.3, 0.3),
            2.0,
        ),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, -1000.0, 0.0),
        1000.0,
        0,
    )));

    // 1: Large clear glass sphere (center)
    materials.push(Material::Dielectric {
        ior: 1.5,
        tint: Color::WHITE,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.0, 1.0, 0.0),
        1.0,
        1,
    )));

    // 2: Blue tinted glass sphere (left)
    materials.push(Material::Dielectric {
        ior: 1.5,
        tint: Color::rgb(0.8, 0.85, 1.0),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(-2.5, 0.8, 0.5),
        0.8,
        2,
    )));

    // 3: Green tinted glass sphere (right)
    materials.push(Material::Dielectric {
        ior: 1.7,
        tint: Color::rgb(0.85, 1.0, 0.85),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(2.5, 0.8, 0.5),
        0.8,
        3,
    )));

    // 4: Small amber glass sphere (foreground)
    materials.push(Material::Dielectric {
        ior: 1.45,
        tint: Color::rgb(1.0, 0.9, 0.7),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(0.8, 0.4, 2.5),
        0.4,
        4,
    )));

    // 5: Diffuse red sphere (for refraction contrast)
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.85, 0.15, 0.15)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(-1.0, 0.5, -1.5),
        0.5,
        5,
    )));

    // 6: Specular mirror sphere (for reflection contrast)
    materials.push(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(1.2, 0.5, -1.5),
        0.5,
        6,
    )));

    // 7: Glossy gold sphere
    materials.push(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.9, 0.75, 0.3)),
        roughness: 0.1,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(-0.7, 0.35, 2.8),
        0.35,
        7,
    )));

    // 8: Small emissive accent light
    materials.push(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.9),
        intensity: 8.0,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(3.0, 4.0, -2.0),
        0.5,
        8,
    )));

    let camera_presets = vec![
        CameraPreset {
            name: "Front Overview",
            position: Vec3::new(0.0, 2.5, 7.0),
            target: Vec3::new(0.0, 0.8, 0.0),
            vfov_degrees: 40.0,
            focus_distance: 7.0,
        },
        CameraPreset {
            name: "Close Up Glass",
            position: Vec3::new(-1.5, 1.2, 3.5),
            target: Vec3::new(0.0, 0.8, 0.0),
            vfov_degrees: 35.0,
            focus_distance: 4.0,
        },
        CameraPreset {
            name: "Low Angle",
            position: Vec3::new(3.0, 0.5, 4.0),
            target: Vec3::new(0.0, 0.8, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 5.0,
        },
    ];

    let mut scene = Scene::new(
        "glass_showcase",
        "Glass Showcase",
        objects,
        materials,
        camera_presets,
    );

    // Load HDR environment map
    match EnvironmentMap::load("assets/env_maps/kloofendal_48d_partly_cloudy_puresky_1k.hdr") {
        Ok(env) => {
            scene = scene.with_env_map(Arc::new(env));
        }
        Err(e) => {
            eprintln!("Warning: Could not load HDR environment map: {}. Using gradient sky.", e);
        }
    }

    scene.with_exposure(1.2)
}
