use std::sync::Arc;

use crate::core::environment::EnvironmentMap;
use crate::core::geometry::{SceneObject, Sphere};
use crate::core::material::Material;
use crate::core::math::{Color, Vec3};
use crate::core::mesh;
use crate::core::scene::{CameraPreset, Scene};
use crate::core::texture::Texture;

/// Scene 6: Model Showcase
/// Demonstrates OBJ mesh loading with smooth normals, showing the Utah teapot
/// in multiple material variants alongside reference spheres.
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

    // 1: Diffuse red teapot (center)
    materials.push(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.85, 0.15, 0.15)),
    });
    match mesh::load_obj(
        "assets/models/teapot.obj",
        1,
        Vec3::new(0.0, 0.0, 0.0),
        1.0,
    ) {
        Ok(tris) => objects.extend(tris),
        Err(e) => eprintln!("Warning: Could not load teapot (diffuse): {}", e),
    }

    // 2: Glossy silver teapot (left)
    materials.push(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.9, 0.9, 0.95)),
        roughness: 0.05,
    });
    match mesh::load_obj(
        "assets/models/teapot.obj",
        2,
        Vec3::new(-3.0, 0.0, 0.0),
        0.9,
    ) {
        Ok(tris) => objects.extend(tris),
        Err(e) => eprintln!("Warning: Could not load teapot (glossy): {}", e),
    }

    // 3: Glass teapot (right)
    materials.push(Material::Dielectric {
        ior: 1.5,
        tint: Color::rgb(0.95, 0.95, 1.0),
    });
    match mesh::load_obj(
        "assets/models/teapot.obj",
        3,
        Vec3::new(3.0, 0.0, 0.0),
        0.9,
    ) {
        Ok(tris) => objects.extend(tris),
        Err(e) => eprintln!("Warning: Could not load teapot (glass): {}", e),
    }

    // 4: Reference glossy gold sphere
    materials.push(Material::Glossy {
        albedo: Texture::solid(Color::rgb(0.9, 0.75, 0.3)),
        roughness: 0.1,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(-1.5, 0.4, 2.5),
        0.4,
        4,
    )));

    // 5: Reference specular mirror sphere
    materials.push(Material::Specular {
        albedo: Texture::solid(Color::rgb(0.95, 0.95, 0.95)),
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(1.5, 0.4, 2.5),
        0.4,
        5,
    )));

    // 6: Emissive accent light
    materials.push(Material::Emissive {
        color: Color::rgb(1.0, 0.95, 0.9),
        intensity: 6.0,
    });
    objects.push(SceneObject::Sphere(Sphere::new(
        Vec3::new(3.0, 5.0, -2.0),
        0.8,
        6,
    )));

    let camera_presets = vec![
        CameraPreset {
            name: "Overview",
            position: Vec3::new(0.0, 3.0, 7.0),
            target: Vec3::new(0.0, 0.6, 0.0),
            vfov_degrees: 45.0,
            focus_distance: 7.0,
        },
        CameraPreset {
            name: "Close Up",
            position: Vec3::new(-1.5, 1.5, 3.5),
            target: Vec3::new(0.0, 0.5, 0.0),
            vfov_degrees: 40.0,
            focus_distance: 4.0,
        },
        CameraPreset {
            name: "Side Angle",
            position: Vec3::new(5.0, 2.0, 3.0),
            target: Vec3::new(0.0, 0.5, 0.0),
            vfov_degrees: 45.0,
            focus_distance: 6.0,
        },
    ];

    let mut scene = Scene::new(
        "model_showcase",
        "Model Showcase",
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
            eprintln!(
                "Warning: Could not load HDR environment map: {}. Using gradient sky.",
                e
            );
        }
    }

    scene.with_exposure(1.2)
}
