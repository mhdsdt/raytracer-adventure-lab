use bytemuck::Zeroable;
use metal::*;

use crate::core::aabb::Aabb;
use crate::core::camera::Camera;
use crate::core::geometry::SceneObject;
use crate::core::material::Material;
use crate::core::math::Vec3;
use crate::core::scene::Scene;
use crate::core::tonemapping::ToneMapper;

use super::grid::build_uniform_grid;
use super::oct_alias::build_octahedral_alias_table;
use super::resources::{
    build_compacted_triangle_blas, build_env_cubemap, create_dummy_cubemap, make_shared_buffer,
    PrivateBufferBatch,
};
use super::types::*;
use crate::gpu::{
    f32_to_f16, pack_texture, MAT_DIELECTRIC, MAT_DIFFUSE, MAT_EMISSIVE, MAT_GLOSSY, MAT_SPECULAR,
    TEX_SOLID,
};

pub struct SceneResources {
    pub grid_cell_spheres_buf: Buffer,
    pub sphere_shade_buf: Buffer,
    pub grid_cells_buf: Buffer,
    pub grid_cell_ids_buf: Buffer,
    pub grid_tri_cells_buf: Buffer,
    pub grid_tri_refs_buf: Buffer,
    pub grid_tris_buf: Buffer,
    pub tri_shading_buf: Buffer,
    pub materials_buf: Buffer,
    pub env_alias_buf: Buffer,
    pub env_cube: Texture,
    pub tri_accel: Option<AccelerationStructure>,
    pub tri_bounds_min: [f32; 4],
    pub tri_bounds_max: [f32; 4],
    pub grid_min: [f32; 4],
    pub grid_max: [f32; 4],
    pub grid_cell_sz: [f32; 4],
    pub grid_inv_cell: [f32; 4],
    pub grid_dims: [u32; 4],
    pub has_tris: bool,
    pub has_grid: bool,
    pub grid_2d: bool,
    pub grid_has_tris: bool,
    pub giant_sphere_count: u32,
    pub giant_opaque: bool,
    pub giant_spheres: [[f32; 4]; MAX_GIANT_SPHERES],
    pub direct_quad_count: u32,
    pub direct_quads: [MetalSphereQuad; MAX_DIRECT_QUADS],
    pub direct_tri_count: u32,
    pub direct_tris: [MetalDirectTri; MAX_DIRECT_TRIS],
    pub has_env_map: bool,
    pub light_count: u32,
    pub has_checker: bool,
    pub has_dielectric: bool,
    pub has_glossy: bool,
    pub has_specular: bool,
    pub alias_size: [u32; 2],
    pub lights: [MetalLight; MAX_METAL_LIGHTS],
}

impl SceneResources {
    pub fn pipeline_key(&self, camera: &Camera, max_bounces: u32, simd_pool: bool) -> PipelineKey {
        PipelineKey {
            has_tris: self.has_tris,
            has_grid: self.has_grid,
            grid_2d: self.grid_2d,
            grid_has_tris: self.grid_has_tris,
            giant_spheres: self.giant_sphere_count,
            direct_quads: self.direct_quad_count,
            direct_tris: self.direct_tri_count,
            has_env_map: self.has_env_map,
            light_count: self.light_count,
            has_dof: camera.aperture_radius > 0.0,
            has_checker: self.has_checker,
            has_dielectric: self.has_dielectric,
            has_glossy: self.has_glossy,
            has_specular: self.has_specular,
            max_bounces,
            giant_opaque: self.giant_opaque,
            simd_pool,
        }
    }

    pub fn build_uniforms(
        &self,
        image_size: [u32; 2],
        camera: &Camera,
        sample_counts: [u32; 3],
        exposure: f32,
        env_rotation: f32,
        tonemapper: ToneMapper,
    ) -> MetalUniforms {
        let half_h = (camera.fov_radians * 0.5).tan();
        let aspect = image_size[0] as f32 / image_size[1] as f32;
        let half_w = half_h * aspect;

        let lower_left = camera.forward - camera.right * half_w + camera.up * half_h;
        let horizontal = camera.right * (2.0 * half_w / image_size[0] as f32);
        let vertical = camera.up * (-2.0 * half_h / image_size[1] as f32);
        let (env_rot_sin, env_rot_cos) = env_rotation.sin_cos();

        MetalUniforms {
            cam_pos: [camera.position.x, camera.position.y, camera.position.z, 0.0],
            cam_lower_left: [lower_left.x, lower_left.y, lower_left.z, 0.0],
            cam_horizontal: [horizontal.x, horizontal.y, horizontal.z, 0.0],
            cam_vertical: [vertical.x, vertical.y, vertical.z, 0.0],
            cam_forward: [camera.forward.x, camera.forward.y, camera.forward.z, 0.0],
            cam_right: [camera.right.x, camera.right.y, camera.right.z, 0.0],
            cam_up: [camera.up.x, camera.up.y, camera.up.z, 0.0],
            tri_bounds_min: self.tri_bounds_min,
            tri_bounds_max: self.tri_bounds_max,
            grid_min: self.grid_min,
            grid_max: self.grid_max,
            grid_cell_sz: self.grid_cell_sz,
            grid_inv_cell: self.grid_inv_cell,
            grid_dims: self.grid_dims,
            image_size,
            sample_index: sample_counts[0],
            samples_per_dispatch: sample_counts[1],
            total_samples: sample_counts[2],
            tonemapper: tonemapper.id(),
            alias_size: self.alias_size,
            aperture_radius: camera.aperture_radius,
            focus_distance: camera.focus_distance,
            exposure,
            env_rot_cos,
            env_rot_sin,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
            lights: self.lights,
            giant_spheres: self.giant_spheres,
            direct_quads: self.direct_quads,
            direct_tris: self.direct_tris,
        }
    }
}

struct RawSphere {
    obj_idx: usize,
    center: Vec3,
    radius: f32,
    material_index: u32,
    aabb: Aabb,
}

struct RawTri {
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    normals: Option<[Vec3; 3]>,
    material_index: u32,
    aabb: Aabb,
}

struct PackedTris {
    direct_tris: [MetalDirectTri; MAX_DIRECT_TRIS],
    direct_tri_count: u32,
    grid_tris: Vec<MetalDirectTri>,
    grid_tri_aabbs: Vec<Aabb>,
    tri_vertices: Vec<[f32; 3]>,
    tri_shading: Vec<MetalTriShading>,
    tri_aabb: Aabb,
}

struct MaterialFlags {
    has_checker: bool,
    has_dielectric: bool,
    has_glossy: bool,
    has_specular: bool,
}

struct GridUpload {
    has_grid: bool,
    min: [f32; 4],
    max: [f32; 4],
    cell_sz: [f32; 4],
    inv_cell: [f32; 4],
    dims: [u32; 4],
    cells: Vec<u32>,
    cell_spheres: Vec<[f32; 4]>,
    cell_ids: Vec<u16>,
    tri_cells: Vec<u32>,
    tri_refs: Vec<u16>,
}

pub fn build_scene_resources(
    device: &DeviceRef,
    queue: &CommandQueueRef,
    equirect_to_cube: &ComputePipelineStateRef,
    env_sampler: &SamplerStateRef,
    scene: &Scene,
) -> anyhow::Result<SceneResources> {
    let (giant_raw, giant_opaque, normal_raw, raw_tris) = classify_primitives(scene);
    let need_sphere_grid = normal_raw.len() > MAX_DIRECT_SPHERES;
    let tris = pack_triangles(&raw_tris, need_sphere_grid);

    let mut sphere_shade = Vec::new();
    let mut obj_to_sphere: Vec<Option<u32>> = vec![None; scene.objects.len()];

    let (giant_spheres, giant_sphere_count) =
        pack_giant_spheres(&giant_raw, &mut sphere_shade, &mut obj_to_sphere);

    let mut direct_quads = [MetalSphereQuad::empty(); MAX_DIRECT_QUADS];
    let (direct_quad_count, grid_raw) = if !need_sphere_grid {
        let n_quads = pack_sphere_quads(
            &normal_raw,
            giant_sphere_count,
            &mut direct_quads,
            &mut sphere_shade,
            &mut obj_to_sphere,
        );
        (n_quads, Vec::new())
    } else {
        let (hoisted, remaining) = hoist_outlier_spheres(normal_raw, &scene.materials);
        let n_quads = pack_sphere_quads(
            &hoisted,
            giant_sphere_count,
            &mut direct_quads,
            &mut sphere_shade,
            &mut obj_to_sphere,
        );
        (n_quads, remaining)
    };

    let grid = build_grid_upload(
        need_sphere_grid,
        giant_sphere_count + direct_quad_count * 4,
        &grid_raw,
        &tris.grid_tri_aabbs,
        &mut sphere_shade,
        &mut obj_to_sphere,
    )?;

    let (materials, flags) = pack_materials(&scene.materials);
    let (lights, light_count) = pack_lights(scene, &obj_to_sphere);
    let (env_cube, env_alias, alias_size, has_env_map) =
        build_env_upload(device, queue, equirect_to_cube, env_sampler, scene);

    let mut batch = PrivateBufferBatch::new(device);
    let grid_cell_spheres_buf = batch.stage(&grid.cell_spheres);
    let sphere_shade_buf = batch.stage(&sphere_shade);
    let grid_cells_buf = batch.stage(&grid.cells);
    let grid_cell_ids_buf = batch.stage(&grid.cell_ids);
    let grid_tri_cells_buf = batch.stage(&grid.tri_cells);
    let grid_tri_refs_buf = batch.stage(&grid.tri_refs);
    let grid_tris_buf = batch.stage(&tris.grid_tris);
    let tri_shading_buf = batch.stage(&tris.tri_shading);
    let materials_buf = batch.stage(&materials);
    let env_alias_buf = batch.stage(&env_alias);
    batch.commit_and_wait(queue);

    let has_tris = !tris.tri_shading.is_empty();
    let grid_has_tris = !tris.grid_tris.is_empty();
    let (tri_accel, tri_bounds_min, tri_bounds_max) =
        build_tri_blas_upload(device, queue, &tris, has_tris);

    Ok(SceneResources {
        grid_cell_spheres_buf,
        sphere_shade_buf,
        grid_cells_buf,
        grid_cell_ids_buf,
        grid_tri_cells_buf,
        grid_tri_refs_buf,
        grid_tris_buf,
        tri_shading_buf,
        materials_buf,
        env_alias_buf,
        env_cube,
        tri_accel,
        tri_bounds_min,
        tri_bounds_max,
        grid_min: grid.min,
        grid_max: grid.max,
        grid_cell_sz: grid.cell_sz,
        grid_inv_cell: grid.inv_cell,
        grid_dims: grid.dims,
        has_tris,
        has_grid: grid.has_grid,
        grid_2d: grid.has_grid && grid.dims[1] == 1,
        grid_has_tris,
        giant_sphere_count,
        giant_opaque,
        giant_spheres,
        direct_quad_count,
        direct_quads,
        direct_tri_count: tris.direct_tri_count,
        direct_tris: tris.direct_tris,
        has_env_map,
        light_count,
        has_checker: flags.has_checker,
        has_dielectric: flags.has_dielectric,
        has_glossy: flags.has_glossy,
        has_specular: flags.has_specular,
        alias_size,
        lights,
    })
}

fn build_grid_upload(
    need_sphere_grid: bool,
    grid_base: u32,
    grid_raw: &[RawSphere],
    grid_tri_aabbs: &[Aabb],
    sphere_shade: &mut Vec<MetalSphereShade>,
    obj_to_sphere: &mut [Option<u32>],
) -> anyhow::Result<GridUpload> {
    if !need_sphere_grid {
        return Ok(GridUpload {
            has_grid: false,
            min: [0.0; 4],
            max: [0.0; 4],
            cell_sz: [1.0; 4],
            inv_cell: [1.0; 4],
            dims: [1, 1, 1, 0],
            cells: Vec::new(),
            cell_spheres: Vec::new(),
            cell_ids: Vec::new(),
            tri_cells: Vec::new(),
            tri_refs: Vec::new(),
        });
    }

    let mut raw_grid_spheres = Vec::with_capacity(grid_raw.len());
    let mut sphere_aabbs = Vec::with_capacity(grid_raw.len());
    for (i, s) in grid_raw.iter().enumerate() {
        raw_grid_spheres.push([s.center.x, s.center.y, s.center.z, s.radius * s.radius]);
        sphere_shade.push(MetalSphereShade {
            center: [s.center.x, s.center.y, s.center.z],
            inv_radius: 1.0 / s.radius,
            material_index: s.material_index,
            _pad: 0,
        });
        obj_to_sphere[s.obj_idx] = Some(grid_base + i as u32);
        sphere_aabbs.push(s.aabb);
    }

    let built = build_uniform_grid(&raw_grid_spheres, &sphere_aabbs, grid_tri_aabbs)?;
    Ok(GridUpload {
        has_grid: true,
        min: [built.min.x, built.min.y, built.min.z, 0.0],
        max: [built.max.x, built.max.y, built.max.z, 0.0],
        cell_sz: [built.cell_sz.x, built.cell_sz.y, built.cell_sz.z, 0.0],
        inv_cell: [built.inv_cell.x, built.inv_cell.y, built.inv_cell.z, 0.0],
        dims: [built.dims[0], built.dims[1], built.dims[2], 0],
        cells: built.cells,
        cell_spheres: built.cell_spheres,
        cell_ids: built.cell_ids,
        tri_cells: built.tri_cells,
        tri_refs: built.tri_refs,
    })
}

fn build_env_upload(
    device: &DeviceRef,
    queue: &CommandQueueRef,
    equirect_to_cube: &ComputePipelineStateRef,
    env_sampler: &SamplerStateRef,
    scene: &Scene,
) -> (Texture, Vec<MetalEnvAlias>, [u32; 2], bool) {
    if let Some(ref env) = scene.env_map {
        let cube = build_env_cubemap(device, queue, equirect_to_cube, env_sampler, env);
        let alias = build_octahedral_alias_table(env, OCT_ALIAS_SIZE, OCT_ALIAS_SIZE);
        (cube, alias, [OCT_ALIAS_SIZE, OCT_ALIAS_SIZE], true)
    } else {
        let cube = create_dummy_cubemap(device);
        let alias = vec![MetalEnvAlias {
            accept_prob_u16: 65535,
            alias_idx: 0,
            pmf_scaled: f32_to_f16(0.25),
            alias_pmf_scaled: f32_to_f16(0.25),
        }];
        (cube, alias, [1, 1], false)
    }
}

fn build_tri_blas_upload(
    device: &DeviceRef,
    queue: &CommandQueueRef,
    tris: &PackedTris,
    has_tris: bool,
) -> (Option<AccelerationStructure>, [f32; 4], [f32; 4]) {
    if !has_tris {
        return (None, [0.0; 4], [0.0; 4]);
    }
    let verts_buf = make_shared_buffer(device, &tris.tri_vertices);
    let accel = build_compacted_triangle_blas(device, queue, &verts_buf, tris.tri_shading.len());
    let pad = 1e-3_f32;
    (
        Some(accel),
        [
            tris.tri_aabb.min.x - pad,
            tris.tri_aabb.min.y - pad,
            tris.tri_aabb.min.z - pad,
            0.0,
        ],
        [
            tris.tri_aabb.max.x + pad,
            tris.tri_aabb.max.y + pad,
            tris.tri_aabb.max.z + pad,
            0.0,
        ],
    )
}

fn classify_primitives(scene: &Scene) -> (Vec<RawSphere>, bool, Vec<RawSphere>, Vec<RawTri>) {
    let mut giant_raw = Vec::new();
    let mut normal_raw = Vec::new();
    let mut raw_tris = Vec::new();
    let mut giant_opaque = true;

    for (obj_idx, obj) in scene.objects.iter().enumerate() {
        match obj {
            SceneObject::Sphere(s) => {
                let raw = RawSphere {
                    obj_idx,
                    center: s.center,
                    radius: s.radius,
                    material_index: s.material_index as u32,
                    aabb: s.aabb(),
                };
                if s.radius >= GIANT_SPHERE_RADIUS && giant_raw.len() < MAX_GIANT_SPHERES {
                    if matches!(
                        scene.materials[s.material_index],
                        Material::Dielectric { .. }
                    ) {
                        giant_opaque = false;
                    }
                    giant_raw.push(raw);
                } else {
                    normal_raw.push(raw);
                }
            }
            SceneObject::Triangle(t) => raw_tris.push(RawTri {
                v0: t.v0,
                v1: t.v1,
                v2: t.v2,
                normals: t.normals,
                material_index: t.material_index as u32,
                aabb: t.aabb(),
            }),
        }
    }

    (giant_raw, giant_opaque, normal_raw, raw_tris)
}

fn pack_triangles(raw_tris: &[RawTri], need_sphere_grid: bool) -> PackedTris {
    let all_tris_flat = raw_tris.iter().all(|t| t.normals.is_none());
    let use_direct_tris =
        !raw_tris.is_empty() && raw_tris.len() <= MAX_DIRECT_TRIS && all_tris_flat;
    let put_tris_in_grid = !use_direct_tris
        && need_sphere_grid
        && !raw_tris.is_empty()
        && raw_tris.len() <= MAX_GRID_FLAT_TRIS
        && all_tris_flat;

    let mut direct_tris = [MetalDirectTri::zeroed(); MAX_DIRECT_TRIS];
    let mut direct_tri_count = 0u32;
    let mut grid_tris = Vec::new();
    let mut grid_tri_aabbs = Vec::new();
    let mut tri_vertices = Vec::new();
    let mut tri_shading = Vec::new();
    let mut tri_aabb = Aabb::EMPTY;

    let pack_flat = |t: &RawTri| -> MetalDirectTri {
        let e1 = t.v1 - t.v0;
        let e2 = t.v2 - t.v0;
        let normal = e1.cross(e2).normalized();
        MetalDirectTri {
            v0: [t.v0.x, t.v0.y, t.v0.z],
            material_index: t.material_index,
            e1: [e1.x, e1.y, e1.z],
            _p1: 0.0,
            e2: [e2.x, e2.y, e2.z],
            _p2: 0.0,
            normal: [normal.x, normal.y, normal.z],
            _p3: 0.0,
        }
    };

    if use_direct_tris {
        direct_tri_count = raw_tris.len() as u32;
        for (slot, t) in direct_tris.iter_mut().zip(raw_tris.iter()) {
            *slot = pack_flat(t);
        }
    } else if put_tris_in_grid {
        for t in raw_tris {
            grid_tris.push(pack_flat(t));
            grid_tri_aabbs.push(t.aabb);
        }
    } else {
        for t in raw_tris {
            tri_vertices.push([t.v0.x, t.v0.y, t.v0.z]);
            tri_vertices.push([t.v1.x, t.v1.y, t.v1.z]);
            tri_vertices.push([t.v2.x, t.v2.y, t.v2.z]);
            tri_aabb.expand(&t.aabb);

            let (n0, n1, n2, has_normals) = if let Some([n0, n1, n2]) = t.normals {
                (pack_half3(n0), pack_half3(n1), pack_half3(n2), 1u16)
            } else {
                let n = pack_half3((t.v1 - t.v0).cross(t.v2 - t.v0).normalized());
                (n, n, n, 0u16)
            };
            tri_shading.push(MetalTriShading {
                n0,
                material_index: t.material_index as u16,
                n1,
                has_normals,
                n2,
                _pad: 0,
            });
        }
    }

    PackedTris {
        direct_tris,
        direct_tri_count,
        grid_tris,
        grid_tri_aabbs,
        tri_vertices,
        tri_shading,
        tri_aabb,
    }
}

fn pack_giant_spheres(
    giant_raw: &[RawSphere],
    sphere_shade: &mut Vec<MetalSphereShade>,
    obj_to_sphere: &mut [Option<u32>],
) -> ([[f32; 4]; MAX_GIANT_SPHERES], u32) {
    let mut giant_spheres = [[0.0_f32; 4]; MAX_GIANT_SPHERES];
    for (i, s) in giant_raw.iter().enumerate() {
        giant_spheres[i] = [s.center.x, s.center.y, s.center.z, s.radius * s.radius];
        sphere_shade.push(MetalSphereShade {
            center: [s.center.x, s.center.y, s.center.z],
            inv_radius: 1.0 / s.radius,
            material_index: s.material_index,
            _pad: 0,
        });
        obj_to_sphere[s.obj_idx] = Some(i as u32);
    }
    (giant_spheres, giant_raw.len() as u32)
}

fn hoist_outlier_spheres(
    normal_raw: Vec<RawSphere>,
    materials: &[Material],
) -> (Vec<RawSphere>, Vec<RawSphere>) {
    let mut radii: Vec<f32> = normal_raw.iter().map(|s| s.radius).collect();
    radii.sort_by(f32::total_cmp);
    let outlier_radius = radii[radii.len() / 2] * 2.0;

    let mut hoisted = Vec::new();
    let mut grid_raw = Vec::new();
    for s in normal_raw {
        let is_light = matches!(
            materials[s.material_index as usize],
            Material::Emissive { .. }
        );
        if (is_light || s.radius > outlier_radius) && hoisted.len() < MAX_DIRECT_SPHERES {
            hoisted.push(s);
        } else {
            grid_raw.push(s);
        }
    }
    (hoisted, grid_raw)
}

fn pack_sphere_quads(
    spheres: &[RawSphere],
    base_shade_index: u32,
    direct_quads: &mut [MetalSphereQuad; MAX_DIRECT_QUADS],
    sphere_shade: &mut Vec<MetalSphereShade>,
    obj_to_sphere: &mut [Option<u32>],
) -> u32 {
    let n_quads = spheres.len().div_ceil(4);
    for (q, quad_slot) in direct_quads.iter_mut().enumerate().take(n_quads) {
        let mut quad = MetalSphereQuad::empty();
        for lane in 0..4 {
            let idx = q * 4 + lane;
            let shade_idx = base_shade_index + idx as u32;
            if let Some(s) = spheres.get(idx) {
                quad.cx[lane] = s.center.x;
                quad.cy[lane] = s.center.y;
                quad.cz[lane] = s.center.z;
                quad.r_sq[lane] = s.radius * s.radius;
                sphere_shade.push(MetalSphereShade {
                    center: [s.center.x, s.center.y, s.center.z],
                    inv_radius: 1.0 / s.radius,
                    material_index: s.material_index,
                    _pad: 0,
                });
                obj_to_sphere[s.obj_idx] = Some(shade_idx);
            } else {
                sphere_shade.push(MetalSphereShade::zeroed());
            }
        }
        *quad_slot = quad;
    }
    n_quads as u32
}

fn pack_materials(materials: &[Material]) -> (Vec<MetalMaterial>, MaterialFlags) {
    let mut flags = MaterialFlags {
        has_checker: false,
        has_dielectric: false,
        has_glossy: false,
        has_specular: false,
    };

    let packed = materials
        .iter()
        .map(|m| match m {
            Material::Diffuse { albedo } => {
                let (a, tt, sc, cb) = pack_texture(albedo);
                flags.has_checker |= tt != TEX_SOLID;
                MetalMaterial {
                    albedo_roughness: pack_half4(a.r(), a.g(), a.b(), 0.0),
                    emission_ior: pack_half4(0.0, 0.0, 0.0, 1.0),
                    checker_scale: pack_half4(cb.r(), cb.g(), cb.b(), sc),
                    meta: [MAT_DIFFUSE as u16, tt as u16, 0, 0],
                }
            }
            Material::Specular { albedo } => {
                flags.has_specular = true;
                let (a, tt, sc, cb) = pack_texture(albedo);
                flags.has_checker |= tt != TEX_SOLID;
                MetalMaterial {
                    albedo_roughness: pack_half4(a.r(), a.g(), a.b(), 0.0),
                    emission_ior: pack_half4(0.0, 0.0, 0.0, 1.0),
                    checker_scale: pack_half4(cb.r(), cb.g(), cb.b(), sc),
                    meta: [MAT_SPECULAR as u16, tt as u16, 0, 0],
                }
            }
            Material::Glossy { albedo, roughness } => {
                flags.has_glossy = true;
                let (a, tt, sc, cb) = pack_texture(albedo);
                flags.has_checker |= tt != TEX_SOLID;
                MetalMaterial {
                    albedo_roughness: pack_half4(a.r(), a.g(), a.b(), *roughness),
                    emission_ior: pack_half4(0.0, 0.0, 0.0, 1.0),
                    checker_scale: pack_half4(cb.r(), cb.g(), cb.b(), sc),
                    meta: [MAT_GLOSSY as u16, tt as u16, 0, 0],
                }
            }
            Material::Emissive { color, intensity } => MetalMaterial {
                albedo_roughness: pack_half4(0.0, 0.0, 0.0, 0.0),
                emission_ior: pack_half4(
                    color.r() * intensity,
                    color.g() * intensity,
                    color.b() * intensity,
                    1.0,
                ),
                checker_scale: pack_half4(0.0, 0.0, 0.0, 0.0),
                meta: [MAT_EMISSIVE as u16, TEX_SOLID as u16, 0, 0],
            },
            Material::Dielectric { ior, tint } => {
                flags.has_dielectric = true;
                MetalMaterial {
                    albedo_roughness: pack_half4(tint.r(), tint.g(), tint.b(), 0.0),
                    emission_ior: pack_half4(0.0, 0.0, 0.0, *ior),
                    checker_scale: pack_half4(0.0, 0.0, 0.0, 0.0),
                    meta: [MAT_DIELECTRIC as u16, TEX_SOLID as u16, 0, 0],
                }
            }
        })
        .collect();

    (packed, flags)
}

fn pack_lights(
    scene: &Scene,
    obj_to_sphere: &[Option<u32>],
) -> ([MetalLight; MAX_METAL_LIGHTS], u32) {
    let mut lights = [MetalLight::zeroed(); MAX_METAL_LIGHTS];
    let mut count = 0u32;
    for l in scene.lights.iter().take(MAX_METAL_LIGHTS) {
        if let Some(sphere_index) = obj_to_sphere[l.object_index] {
            lights[count as usize] = MetalLight {
                center_radius: [l.center.x, l.center.y, l.center.z, l.radius],
                emission: [l.emission.r(), l.emission.g(), l.emission.b()],
                sphere_index,
            };
            count += 1;
        }
    }
    (lights, count)
}

fn pack_half3(v: Vec3) -> [u16; 3] {
    [f32_to_f16(v.x), f32_to_f16(v.y), f32_to_f16(v.z)]
}

fn pack_half4(x: f32, y: f32, z: f32, w: f32) -> [u16; 4] {
    [f32_to_f16(x), f32_to_f16(y), f32_to_f16(z), f32_to_f16(w)]
}
