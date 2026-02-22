use std::sync::Arc;

use super::bvh::BvhNode;
use super::environment::EnvironmentMap;
use super::geometry::{HitRecord, SceneObject};
use super::material::Material;
use super::math::{Color, Ray, Vec3};

/// A complete scene: objects, materials, BVH, environment, and metadata.
#[allow(dead_code)]
pub struct Scene {
    pub id: &'static str,
    pub name: &'static str,
    pub objects: Vec<SceneObject>,
    pub materials: Vec<Material>,
    pub camera_presets: Vec<CameraPreset>,
    pub env_map: Option<Arc<EnvironmentMap>>,
    pub exposure: f32,
    bvh: BvhNode,
}

#[derive(Debug, Clone)]
pub struct CameraPreset {
    pub name: &'static str,
    pub position: super::math::Vec3,
    pub target: super::math::Vec3,
    pub vfov_degrees: f32,
    pub focus_distance: f32,
}

impl Scene {
    pub fn new(
        id: &'static str,
        name: &'static str,
        objects: Vec<SceneObject>,
        materials: Vec<Material>,
        camera_presets: Vec<CameraPreset>,
    ) -> Self {
        let mut indices: Vec<usize> = (0..objects.len()).collect();
        let bvh = BvhNode::build(&objects, &mut indices);
        Scene {
            id,
            name,
            objects,
            materials,
            camera_presets,
            env_map: None,
            exposure: 1.0,
            bvh,
        }
    }

    /// Set the HDR environment map for this scene.
    pub fn with_env_map(mut self, env_map: Arc<EnvironmentMap>) -> Self {
        self.env_map = Some(env_map);
        self
    }

    /// Set the exposure for tonemapping.
    pub fn with_exposure(mut self, exposure: f32) -> Self {
        self.exposure = exposure;
        self
    }

    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        self.bvh.hit(ray, t_min, t_max, &self.objects)
    }

    /// Sample the environment: use HDR map if available, otherwise gradient sky.
    pub fn sample_environment(&self, ray: &Ray) -> Color {
        if let Some(ref env_map) = self.env_map {
            env_map.sample(ray.direction)
        } else {
            gradient_sky(ray)
        }
    }
}

/// Simple gradient sky fallback. Blue to white based on ray direction Y.
fn gradient_sky(ray: &Ray) -> Color {
    let unit_dir = ray.direction.normalized();
    let t = 0.5 * (unit_dir.y + 1.0);
    Vec3::lerp(Color::WHITE, Color::rgb(0.5, 0.7, 1.0), t)
}
