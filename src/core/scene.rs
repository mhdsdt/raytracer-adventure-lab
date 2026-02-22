use super::bvh::BvhNode;
use super::geometry::{HitRecord, SceneObject};
use super::material::Material;
use super::math::Ray;

/// A complete scene: objects, materials, BVH, and metadata.
pub struct Scene {
    pub id: &'static str,
    pub name: &'static str,
    pub objects: Vec<SceneObject>,
    pub materials: Vec<Material>,
    pub camera_presets: Vec<CameraPreset>,
    bvh: BvhNode,
}

/// A named camera preset within a scene.
#[derive(Debug, Clone)]
pub struct CameraPreset {
    pub name: &'static str,
    pub position: super::math::Vec3,
    pub target: super::math::Vec3,
    pub vfov_degrees: f32,
    pub focus_distance: f32,
}

impl Scene {
    /// Construct a scene and build its BVH.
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
            bvh,
        }
    }

    /// Number of objects in the scene.
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// Find the closest intersection using the BVH.
    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        self.bvh.hit(ray, t_min, t_max, &self.objects)
    }
}
