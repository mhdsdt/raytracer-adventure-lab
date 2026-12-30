use crate::core::bvh::BvhNode;
use crate::core::geometry::SceneObject;
use crate::core::material::Material;
use crate::core::scene::Scene;

use super::types::*;
use crate::gpu::{
    pack_texture, MAT_DIELECTRIC, MAT_DIFFUSE, MAT_EMISSIVE, MAT_GLOSSY, MAT_SPECULAR, TEX_SOLID,
};

const LEAF_TAG_SPHERES: u32 = 0 << 30;
const LEAF_TAG_TRIANGLES: u32 = 1 << 30;
const LEAF_TAG_MIXED: u32 = 2 << 30;

pub struct GpuEnvMapData {
    pub pixels: Vec<[f32; 4]>,
    pub width: u32,
    pub height: u32,
    pub alias_width: u32,
    pub alias_height: u32,
    pub has_env_map: bool,
}

pub struct GpuSceneData {
    pub spheres: Vec<GpuSphere>,
    pub tri_geom: Vec<GpuTriGeom>,
    pub tri_normals: Vec<GpuTriNormals>,
    pub materials: Vec<GpuMaterial>,
    pub bvh_nodes: Vec<GpuBvhNode>,
    pub prim_refs: Vec<GpuPrimRef>,
    pub lights: Vec<GpuLight>,
    pub env_alias: Vec<GpuEnvAlias>,
    pub env_map: GpuEnvMapData,
}

pub fn upload_scene(scene: &Scene) -> GpuSceneData {
    let mut packer = BvhPacker::new(scene.objects.len());
    packer.flatten(&scene.bvh, &scene.objects);

    let materials = pack_materials(&scene.materials);
    let lights = pack_lights(scene, &packer.obj_to_sphere);
    let (env_map, env_alias) = pack_env_map(scene);

    GpuSceneData {
        spheres: packer.spheres,
        tri_geom: packer.tri_geom,
        tri_normals: packer.tri_normals,
        materials,
        bvh_nodes: packer.nodes,
        prim_refs: packer.prim_refs,
        lights,
        env_alias,
        env_map,
    }
}

struct BvhPacker {
    spheres: Vec<GpuSphere>,
    tri_geom: Vec<GpuTriGeom>,
    tri_normals: Vec<GpuTriNormals>,
    nodes: Vec<GpuBvhNode>,
    prim_refs: Vec<GpuPrimRef>,
    obj_to_sphere: Vec<Option<u32>>,
}

impl BvhPacker {
    fn new(object_count: usize) -> Self {
        BvhPacker {
            spheres: Vec::new(),
            tri_geom: Vec::new(),
            tri_normals: Vec::new(),
            nodes: Vec::new(),
            prim_refs: Vec::new(),
            obj_to_sphere: vec![None; object_count],
        }
    }

    fn pack_object(&mut self, obj: &SceneObject) -> (u32, u32) {
        match obj {
            SceneObject::Sphere(s) => {
                let idx = self.spheres.len() as u32;
                self.spheres.push(GpuSphere {
                    center_radius: [s.center.x, s.center.y, s.center.z, s.radius],
                    material_index: s.material_index as u32,
                    _pad: [0; 3],
                });
                (0, idx)
            }
            SceneObject::Triangle(t) => {
                let idx = self.tri_geom.len() as u32;
                let e1 = t.v1 - t.v0;
                let e2 = t.v2 - t.v0;
                let (n0, n1, n2, has_normals) = if let Some([n0, n1, n2]) = t.normals {
                    (
                        [n0.x, n0.y, n0.z, 0.0],
                        [n1.x, n1.y, n1.z, 0.0],
                        [n2.x, n2.y, n2.z, 0.0],
                        1u32,
                    )
                } else {
                    let flat = e1.cross(e2).normalized();
                    let n = [flat.x, flat.y, flat.z, 0.0];
                    (n, n, n, 0u32)
                };
                self.tri_geom.push(GpuTriGeom {
                    v0: [t.v0.x, t.v0.y, t.v0.z],
                    material_index: t.material_index as u32,
                    e1: [e1.x, e1.y, e1.z],
                    has_normals,
                    e2: [e2.x, e2.y, e2.z],
                    _pad: 0,
                });
                self.tri_normals.push(GpuTriNormals { n0, n1, n2 });
                (1, idx)
            }
        }
    }

    fn flatten(&mut self, node: &BvhNode, objects: &[SceneObject]) -> u32 {
        let my_index = self.nodes.len() as u32;
        self.nodes.push(GpuBvhNode {
            bbox_min: [0.0; 3],
            left_or_first: 0,
            bbox_max: [0.0; 3],
            right_or_neg_count: 0,
        });

        match node {
            BvhNode::Leaf { indices, bounds } => {
                let count = indices.len() as i32;
                let all_spheres = indices
                    .iter()
                    .all(|&i| matches!(objects[i], SceneObject::Sphere(_)));
                let all_tris = indices
                    .iter()
                    .all(|&i| matches!(objects[i], SceneObject::Triangle(_)));

                let encoded_first = if all_spheres {
                    let first = self.spheres.len() as u32;
                    for &obj_idx in indices {
                        let (_, prim_index) = self.pack_object(&objects[obj_idx]);
                        self.obj_to_sphere[obj_idx] = Some(prim_index);
                    }
                    LEAF_TAG_SPHERES | first
                } else if all_tris {
                    let first = self.tri_geom.len() as u32;
                    for &obj_idx in indices {
                        self.pack_object(&objects[obj_idx]);
                    }
                    LEAF_TAG_TRIANGLES | first
                } else {
                    let first = self.prim_refs.len() as u32;
                    for &obj_idx in indices {
                        let (prim_type, prim_index) = self.pack_object(&objects[obj_idx]);
                        if prim_type == 0 {
                            self.obj_to_sphere[obj_idx] = Some(prim_index);
                        }
                        self.prim_refs.push(GpuPrimRef {
                            prim_type,
                            prim_index,
                        });
                    }
                    LEAF_TAG_MIXED | first
                };

                self.nodes[my_index as usize] = GpuBvhNode {
                    bbox_min: [bounds.min.x, bounds.min.y, bounds.min.z],
                    left_or_first: encoded_first,
                    bbox_max: [bounds.max.x, bounds.max.y, bounds.max.z],
                    right_or_neg_count: -count,
                };
            }
            BvhNode::Interior {
                left,
                right,
                bounds,
            } => {
                let left_idx = self.flatten(left, objects);
                let right_idx = self.flatten(right, objects);
                self.nodes[my_index as usize] = GpuBvhNode {
                    bbox_min: [bounds.min.x, bounds.min.y, bounds.min.z],
                    left_or_first: left_idx,
                    bbox_max: [bounds.max.x, bounds.max.y, bounds.max.z],
                    right_or_neg_count: right_idx as i32,
                };
            }
        }

        my_index
    }
}

fn pack_lights(scene: &Scene, obj_to_sphere: &[Option<u32>]) -> Vec<GpuLight> {
    scene
        .lights
        .iter()
        .take(MAX_GPU_LIGHTS)
        .filter_map(|light| {
            let sphere_index = obj_to_sphere[light.object_index]?;
            Some(GpuLight {
                center_radius: [light.center.x, light.center.y, light.center.z, light.radius],
                emission: [light.emission.r(), light.emission.g(), light.emission.b()],
                sphere_index,
            })
        })
        .collect()
}

fn pack_materials(materials: &[Material]) -> Vec<GpuMaterial> {
    materials
        .iter()
        .map(|mat| match mat {
            Material::Diffuse { albedo } => {
                let (color, tex_type, checker_scale, checker_b) = pack_texture(albedo);
                GpuMaterial {
                    albedo: [color.r(), color.g(), color.b()],
                    material_type: MAT_DIFFUSE,
                    emission: [0.0; 3],
                    emission_intensity: 0.0,
                    roughness: 0.0,
                    ior: 0.0,
                    checker_scale,
                    texture_type: tex_type,
                    checker_color_b: [checker_b.r(), checker_b.g(), checker_b.b()],
                    _pad: 0,
                }
            }
            Material::Specular { albedo } => {
                let (color, tex_type, checker_scale, checker_b) = pack_texture(albedo);
                GpuMaterial {
                    albedo: [color.r(), color.g(), color.b()],
                    material_type: MAT_SPECULAR,
                    emission: [0.0; 3],
                    emission_intensity: 0.0,
                    roughness: 0.0,
                    ior: 0.0,
                    checker_scale,
                    texture_type: tex_type,
                    checker_color_b: [checker_b.r(), checker_b.g(), checker_b.b()],
                    _pad: 0,
                }
            }
            Material::Glossy { albedo, roughness } => {
                let (color, tex_type, checker_scale, checker_b) = pack_texture(albedo);
                GpuMaterial {
                    albedo: [color.r(), color.g(), color.b()],
                    material_type: MAT_GLOSSY,
                    emission: [0.0; 3],
                    emission_intensity: 0.0,
                    roughness: *roughness,
                    ior: 0.0,
                    checker_scale,
                    texture_type: tex_type,
                    checker_color_b: [checker_b.r(), checker_b.g(), checker_b.b()],
                    _pad: 0,
                }
            }
            Material::Emissive { color, intensity } => GpuMaterial {
                albedo: [0.0; 3],
                material_type: MAT_EMISSIVE,
                emission: [color.r(), color.g(), color.b()],
                emission_intensity: *intensity,
                roughness: 0.0,
                ior: 0.0,
                checker_scale: 0.0,
                texture_type: TEX_SOLID,
                checker_color_b: [0.0; 3],
                _pad: 0,
            },
            Material::Dielectric { ior, tint } => GpuMaterial {
                albedo: [tint.r(), tint.g(), tint.b()],
                material_type: MAT_DIELECTRIC,
                emission: [0.0; 3],
                emission_intensity: 0.0,
                roughness: 0.0,
                ior: *ior,
                checker_scale: 0.0,
                texture_type: TEX_SOLID,
                checker_color_b: [0.0; 3],
                _pad: 0,
            },
        })
        .collect()
}

fn pack_env_map(scene: &Scene) -> (GpuEnvMapData, Vec<GpuEnvAlias>) {
    if let Some(ref env_map) = scene.env_map {
        let (width, height, pixels) = env_map.as_raw_data();
        let (alias_width, alias_height) = env_map.alias_dims();
        let rgba: Vec<[f32; 4]> = pixels.iter().map(|c| [c.r(), c.g(), c.b(), 1.0]).collect();
        let alias: Vec<GpuEnvAlias> = env_map
            .alias_table()
            .iter()
            .map(|e| GpuEnvAlias {
                accept_prob: e.accept_prob,
                alias: e.alias,
                pmf: e.pmf,
                _pad: 0,
            })
            .collect();
        (
            GpuEnvMapData {
                pixels: rgba,
                width,
                height,
                alias_width,
                alias_height,
                has_env_map: true,
            },
            alias,
        )
    } else {
        (
            GpuEnvMapData {
                pixels: vec![[1.0, 1.0, 1.0, 1.0]],
                width: 1,
                height: 1,
                alias_width: 1,
                alias_height: 1,
                has_env_map: false,
            },
            vec![GpuEnvAlias {
                accept_prob: 1.0,
                alias: 0,
                pmf: 1.0,
                _pad: 0,
            }],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::math::{Color, Vec3};
    use crate::core::scene::{CameraPreset, SceneBuilder};
    use crate::core::texture::Texture;

    #[test]
    fn packs_mixed_leaf_and_remaps_light_indices() {
        let mut b = SceneBuilder::new("Mixed");
        let diff = b.add_material(Material::Diffuse {
            albedo: Texture::solid(Color::WHITE),
        });
        let light = b.add_material(Material::Emissive {
            color: Color::WHITE,
            intensity: 4.0,
        });
        b.add_triangle(
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            diff,
        )
        .add_sphere(Vec3::new(0.0, 0.5, 0.1), 0.2, light)
        .add_camera(CameraPreset {
            name: "Cam",
            position: Vec3::new(0.0, 0.5, 4.0),
            target: Vec3::ZERO,
            vfov_degrees: 45.0,
            focus_distance: 4.0,
        });

        let data = upload_scene(&b.build());
        assert_eq!(data.spheres.len(), 1);
        assert_eq!(data.tri_geom.len(), 1);
        assert_eq!(data.tri_normals.len(), 1);
        assert_eq!(data.lights.len(), 1);
        assert_eq!(data.lights[0].sphere_index, 0);
        assert_eq!(data.bvh_nodes[0].left_or_first & (3 << 30), LEAF_TAG_MIXED);
        assert_eq!(data.prim_refs.len(), 2);
    }
}
