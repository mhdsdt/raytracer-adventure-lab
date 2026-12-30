mod camera_dof_study;
mod glass_showcase;
mod materials_lighting_showcase;
mod mixed_geometry_validation;
mod model_showcase;
mod stress_test;

use std::sync::Arc;

use crate::core::environment::EnvironmentMap;
use crate::core::scene::Scene;

const DEFAULT_HDR_ENV_PATH: &str = "assets/env_maps/kloofendal_48d_partly_cloudy_puresky_1k.hdr";

struct SceneRegistryEntry {
    id: &'static str,
    name: &'static str,
    create: fn() -> Scene,
}

const REGISTRY: &[SceneRegistryEntry] = &[
    SceneRegistryEntry {
        id: "materials_lighting",
        name: "Materials & Lighting",
        create: materials_lighting_showcase::create,
    },
    SceneRegistryEntry {
        id: "mixed_geometry",
        name: "Mixed Geometry",
        create: mixed_geometry_validation::create,
    },
    SceneRegistryEntry {
        id: "camera_dof_study",
        name: "Camera & DOF Study",
        create: camera_dof_study::create,
    },
    SceneRegistryEntry {
        id: "stress_test",
        name: "Stress Test",
        create: stress_test::create,
    },
    SceneRegistryEntry {
        id: "glass_showcase",
        name: "Glass Showcase",
        create: glass_showcase::create,
    },
    SceneRegistryEntry {
        id: "model_showcase",
        name: "Model Showcase",
        create: model_showcase::create,
    },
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

pub(crate) fn load_default_env_map() -> Option<Arc<EnvironmentMap>> {
    match EnvironmentMap::load(DEFAULT_HDR_ENV_PATH) {
        Ok(env) => Some(Arc::new(env)),
        Err(e) => {
            eprintln!(
                "Warning: Could not load HDR environment map '{}': {}. Falling back to sky gradient.",
                DEFAULT_HDR_ENV_PATH, e
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::aabb::Aabb;
    use crate::core::geometry::SceneObject;

    #[test]
    fn all_registered_scenes_satisfy_structural_invariants() {
        for id in scene_ids() {
            let scene = find_scene(id).expect("registered scene must build");
            assert!(!scene.objects.is_empty(), "Scene '{}' has no objects", id);
            assert!(
                !scene.camera_presets.is_empty(),
                "Scene '{}' has no camera presets",
                id
            );
            for obj in &scene.objects {
                assert!(
                    obj.material_index() < scene.materials.len(),
                    "Scene '{}' has out-of-bounds material_index",
                    id
                );
                if let SceneObject::Sphere(s) = obj {
                    assert!(
                        s.radius.is_finite() && s.radius > 0.0,
                        "Scene '{}' has invalid sphere radius {}",
                        id,
                        s.radius
                    );
                }
            }
            let depth = scene.bvh.max_depth();
            assert!(
                depth < 32,
                "Scene '{}' BVH depth {} exceeds GPU stack size 32",
                id,
                depth
            );
        }
    }

    #[test]
    fn model_showcase_teapots_do_not_overlap() {
        let scene = find_scene("model_showcase").unwrap();
        let mut bounds: [Option<Aabb>; 3] = [None, None, None];
        for obj in &scene.objects {
            if let SceneObject::Triangle(t) = obj {
                if (1..=3).contains(&t.material_index) {
                    let slot = &mut bounds[t.material_index - 1];
                    let tri_bb = t.aabb();
                    *slot = Some(match *slot {
                        Some(acc) => Aabb::merge(&acc, &tri_bb),
                        None => tri_bb,
                    });
                }
            }
        }
        let boxes: Vec<Aabb> = bounds
            .into_iter()
            .map(|o| o.expect("teapot missing"))
            .collect();
        for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                let overlap_x = boxes[i].min.x < boxes[j].max.x && boxes[j].min.x < boxes[i].max.x;
                let overlap_y = boxes[i].min.y < boxes[j].max.y && boxes[j].min.y < boxes[i].max.y;
                let overlap_z = boxes[i].min.z < boxes[j].max.z && boxes[j].min.z < boxes[i].max.z;
                assert!(
                    !(overlap_x && overlap_y && overlap_z),
                    "Teapots {} and {} overlap: {:?} vs {:?}",
                    i + 1,
                    j + 1,
                    boxes[i],
                    boxes[j]
                );
            }
        }
    }
}
