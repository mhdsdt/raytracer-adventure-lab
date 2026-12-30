use std::sync::Arc;

use super::bvh::BvhNode;
use super::camera::Camera;
use super::environment::EnvironmentMap;
use super::geometry::{HitRecord, SceneObject, Sphere, Triangle};
use super::material::Material;
use super::math::{Color, Ray, Vec3};
use super::mesh::MeshData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialId(usize);

impl MaterialId {
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EmissiveLight {
    pub object_index: usize,
    pub center: Vec3,
    pub radius: f32,
    pub emission: Color,
}

#[derive(Debug, Clone)]
pub struct CameraPreset {
    pub name: &'static str,
    pub position: Vec3,
    pub target: Vec3,
    pub vfov_degrees: f32,
    pub focus_distance: f32,
}

impl CameraPreset {
    pub fn to_camera(&self, aspect_ratio: f32, aperture_radius: f32) -> Camera {
        Camera::look_at(
            self.position,
            self.target,
            self.vfov_degrees,
            aspect_ratio,
            self.focus_distance,
            aperture_radius,
        )
    }
}

pub struct Scene {
    pub name: &'static str,
    pub objects: Vec<SceneObject>,
    pub materials: Vec<Material>,
    pub camera_presets: Vec<CameraPreset>,
    pub env_map: Option<Arc<EnvironmentMap>>,
    pub env_rotation: f32,
    pub exposure: f32,
    pub lights: Vec<EmissiveLight>,
    pub bvh: BvhNode,
}

impl Scene {
    pub fn new(
        name: &'static str,
        objects: Vec<SceneObject>,
        materials: Vec<Material>,
        camera_presets: Vec<CameraPreset>,
    ) -> Self {
        debug_assert!(
            !camera_presets.is_empty(),
            "Scene '{}' must define at least one camera preset",
            name
        );
        debug_assert!(
            objects.iter().all(|o| o.material_index() < materials.len()),
            "Scene '{}' has an out-of-bounds material_index",
            name
        );

        let lights: Vec<EmissiveLight> = objects
            .iter()
            .enumerate()
            .filter_map(|(obj_idx, obj)| {
                let SceneObject::Sphere(s) = obj else {
                    return None;
                };
                if let Material::Emissive { color, intensity } = materials[s.material_index] {
                    if intensity > 0.0 {
                        return Some(EmissiveLight {
                            object_index: obj_idx,
                            center: s.center,
                            radius: s.radius,
                            emission: color * intensity,
                        });
                    }
                }
                None
            })
            .collect();

        let mut indices: Vec<usize> = (0..objects.len()).collect();
        let bvh = BvhNode::build(&objects, &mut indices);
        Scene {
            name,
            objects,
            materials,
            camera_presets,
            env_map: None,
            env_rotation: 0.0,
            exposure: 1.0,
            lights,
            bvh,
        }
    }

    pub fn with_env_map(mut self, env_map: Arc<EnvironmentMap>) -> Self {
        self.env_map = Some(env_map);
        self
    }

    pub fn with_env_rotation(mut self, radians: f32) -> Self {
        self.env_rotation = radians;
        self
    }

    pub fn with_exposure(mut self, exposure: f32) -> Self {
        self.exposure = exposure;
        self
    }

    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    pub fn default_camera(&self, width: u32, height: u32, aperture_radius: f32) -> Camera {
        let aspect = width as f32 / height as f32;
        self.camera_presets[0].to_camera(aspect, aperture_radius)
    }

    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        self.bvh.hit(ray, t_min, t_max, &self.objects)
    }

    pub fn hit_any(&self, ray: &Ray, t_min: f32, t_max: f32) -> bool {
        self.bvh.hit_any(ray, t_min, t_max, &self.objects)
    }

    pub fn sample_environment(&self, ray: &Ray) -> Color {
        if let Some(ref env_map) = self.env_map {
            env_map.sample(ray.direction, self.env_rotation)
        } else {
            gradient_sky(ray.direction)
        }
    }
}

pub struct SceneBuilder {
    name: &'static str,
    objects: Vec<SceneObject>,
    materials: Vec<Material>,
    camera_presets: Vec<CameraPreset>,
    env_map: Option<Arc<EnvironmentMap>>,
    env_rotation: f32,
    exposure: f32,
}

impl SceneBuilder {
    pub fn new(name: &'static str) -> Self {
        SceneBuilder {
            name,
            objects: Vec::new(),
            materials: Vec::new(),
            camera_presets: Vec::new(),
            env_map: None,
            env_rotation: 0.0,
            exposure: 1.0,
        }
    }

    pub fn add_material(&mut self, material: Material) -> MaterialId {
        let id = MaterialId(self.materials.len());
        self.materials.push(material);
        id
    }

    pub fn add_sphere(&mut self, center: Vec3, radius: f32, material: MaterialId) -> &mut Self {
        self.objects
            .push(SceneObject::Sphere(Sphere::new(center, radius, material.0)));
        self
    }

    pub fn add_triangle(
        &mut self,
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        material: MaterialId,
    ) -> &mut Self {
        self.objects
            .push(SceneObject::Triangle(Triangle::new(v0, v1, v2, material.0)));
        self
    }

    pub fn add_mesh_instance(
        &mut self,
        mesh: &MeshData,
        material: MaterialId,
        translation: Vec3,
        scale: f32,
        yaw_degrees: f32,
    ) -> &mut Self {
        self.objects
            .extend(mesh.instantiate(material.0, translation, scale, yaw_degrees));
        self
    }

    pub fn add_camera(&mut self, preset: CameraPreset) -> &mut Self {
        self.camera_presets.push(preset);
        self
    }

    pub fn env_map(&mut self, env_map: Arc<EnvironmentMap>) -> &mut Self {
        self.env_map = Some(env_map);
        self
    }

    pub fn env_rotation(&mut self, radians: f32) -> &mut Self {
        self.env_rotation = radians;
        self
    }

    pub fn exposure(&mut self, exposure: f32) -> &mut Self {
        self.exposure = exposure;
        self
    }

    pub fn build(self) -> Scene {
        let mut scene = Scene::new(self.name, self.objects, self.materials, self.camera_presets);
        if let Some(env_map) = self.env_map {
            scene = scene.with_env_map(env_map);
        }
        scene
            .with_env_rotation(self.env_rotation)
            .with_exposure(self.exposure)
    }
}

pub fn gradient_sky(direction: Vec3) -> Color {
    let dir = direction.normalized();
    let h = dir.y.clamp(0.0, 1.0);
    let t = h.powf(0.5);
    let horizon = Color::rgb(1.20, 1.30, 1.42);
    let zenith = Color::rgb(0.42, 0.70, 1.22);
    let sky = Vec3::lerp(horizon, zenith, t);

    let sun_dir = Vec3::new(0.35, 0.75, 0.55).normalized();
    let sun_glow = dir.dot(sun_dir).max(0.0).powi(6);
    sky + Color::rgb(0.35, 0.28, 0.16) * sun_glow
}
