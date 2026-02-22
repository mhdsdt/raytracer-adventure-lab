use crate::core::scene::Scene;

use super::camera_dof_study;
use super::glass_showcase;
use super::materials_lighting_showcase;
use super::mixed_geometry_validation;
use super::model_showcase;
use super::stress_test;

struct SceneRegistryEntry {
    id: &'static str,
    name: &'static str,
    create: fn() -> Scene,
}

const REGISTRY: &[SceneRegistryEntry] = &[
    SceneRegistryEntry { id: "materials_lighting", name: "Materials & Lighting", create: materials_lighting_showcase::create },
    SceneRegistryEntry { id: "mixed_geometry", name: "Mixed Geometry", create: mixed_geometry_validation::create },
    SceneRegistryEntry { id: "camera_dof_study", name: "Camera & DOF Study", create: camera_dof_study::create },
    SceneRegistryEntry { id: "stress_test", name: "Stress Test", create: stress_test::create },
    SceneRegistryEntry { id: "glass_showcase", name: "Glass Showcase", create: glass_showcase::create },
    SceneRegistryEntry { id: "model_showcase", name: "Model Showcase", create: model_showcase::create },
];

pub fn find_scene(id: &str) -> Option<Scene> {
    REGISTRY.iter().find(|e| e.id == id).map(|e| (e.create)())
}

pub fn scene_ids() -> Vec<&'static str> {
    REGISTRY.iter().map(|e| e.id).collect()
}

pub fn scene_entries() -> Vec<(&'static str, &'static str)> {
    REGISTRY.iter().map(|e| (e.id, e.name)).collect()
}
