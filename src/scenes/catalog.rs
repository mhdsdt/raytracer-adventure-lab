use crate::core::scene::Scene;

use super::camera_dof_study;
use super::glass_showcase;
use super::materials_lighting_showcase;
use super::mixed_geometry_validation;
use super::model_showcase;
use super::stress_test;

#[allow(dead_code)]
pub fn all_scenes() -> Vec<Scene> {
    vec![
        materials_lighting_showcase::create(),
        mixed_geometry_validation::create(),
        camera_dof_study::create(),
        stress_test::create(),
        glass_showcase::create(),
        model_showcase::create(),
    ]
}

pub fn find_scene(id: &str) -> Option<Scene> {
    match id {
        "materials_lighting" => Some(materials_lighting_showcase::create()),
        "mixed_geometry" => Some(mixed_geometry_validation::create()),
        "camera_dof_study" => Some(camera_dof_study::create()),
        "stress_test" => Some(stress_test::create()),
        "glass_showcase" => Some(glass_showcase::create()),
        "model_showcase" => Some(model_showcase::create()),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn default_scene() -> Scene {
    materials_lighting_showcase::create()
}

pub fn scene_ids() -> Vec<&'static str> {
    vec![
        "materials_lighting",
        "mixed_geometry",
        "camera_dof_study",
        "stress_test",
        "glass_showcase",
        "model_showcase",
    ]
}

/// Lightweight scene metadata (id, name) without creating scenes.
pub fn scene_entries() -> Vec<(&'static str, &'static str)> {
    vec![
        ("materials_lighting", "Materials & Lighting"),
        ("mixed_geometry", "Mixed Geometry"),
        ("camera_dof_study", "Camera & DOF Study"),
        ("stress_test", "Stress Test"),
        ("glass_showcase", "Glass Showcase"),
        ("model_showcase", "Model Showcase"),
    ]
}
