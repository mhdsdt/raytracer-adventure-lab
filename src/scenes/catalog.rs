use crate::core::scene::Scene;

use super::camera_dof_study;
use super::glass_showcase;
use super::materials_lighting_showcase;
use super::mixed_geometry_validation;
use super::stress_test;

pub fn all_scenes() -> Vec<Scene> {
    vec![
        materials_lighting_showcase::create(),
        mixed_geometry_validation::create(),
        camera_dof_study::create(),
        stress_test::create(),
        glass_showcase::create(),
    ]
}

pub fn find_scene(id: &str) -> Option<Scene> {
    all_scenes().into_iter().find(|s| s.id == id)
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
    ]
}
