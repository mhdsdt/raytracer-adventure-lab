use bytemuck::{Pod, Zeroable};

pub const MAX_METAL_LIGHTS: usize = 16;
pub const MAX_GIANT_SPHERES: usize = 4;
pub const MAX_DIRECT_QUADS: usize = 4;
pub const MAX_DIRECT_SPHERES: usize = MAX_DIRECT_QUADS * 4;
pub const MAX_DIRECT_TRIS: usize = 8;
pub const MAX_GRID_FLAT_TRIS: usize = 64;
pub const GIANT_SPHERE_RADIUS: f32 = 50.0;
pub const ENV_CUBE_SIZE: u32 = 512;
pub const OCT_ALIAS_SIZE: u32 = 128;
pub const SIMD_POOL_MIN_BATCH: u32 = 32;

pub const FC_HAS_TRIS: u64 = 0;
pub const FC_HAS_GRID: u64 = 1;
pub const FC_GRID_2D: u64 = 2;
pub const FC_GRID_HAS_TRIS: u64 = 3;
pub const FC_GIANT_SPHERES: u64 = 4;
pub const FC_DIRECT_QUADS: u64 = 5;
pub const FC_HAS_ENV_MAP: u64 = 6;
pub const FC_LIGHT_COUNT: u64 = 7;
pub const FC_HAS_DOF: u64 = 8;
pub const FC_HAS_CHECKER: u64 = 9;
pub const FC_HAS_DIELECTRIC: u64 = 10;
pub const FC_HAS_GLOSSY: u64 = 11;
pub const FC_HAS_SPECULAR: u64 = 12;
pub const FC_MAX_BOUNCES: u64 = 13;
pub const FC_DIRECT_TRIS: u64 = 14;
pub const FC_GIANT_OPAQUE: u64 = 15;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalLight {
    pub center_radius: [f32; 4],
    pub emission: [f32; 3],
    pub sphere_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalSphereQuad {
    pub cx: [f32; 4],
    pub cy: [f32; 4],
    pub cz: [f32; 4],
    pub r_sq: [f32; 4],
}

impl MetalSphereQuad {
    pub fn empty() -> Self {
        MetalSphereQuad {
            cx: [0.0; 4],
            cy: [0.0; 4],
            cz: [0.0; 4],
            r_sq: [-1.0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalDirectTri {
    pub v0: [f32; 3],
    pub material_index: u32,
    pub e1: [f32; 3],
    pub _p1: f32,
    pub e2: [f32; 3],
    pub _p2: f32,
    pub normal: [f32; 3],
    pub _p3: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalUniforms {
    pub cam_pos: [f32; 4],
    pub cam_lower_left: [f32; 4],
    pub cam_horizontal: [f32; 4],
    pub cam_vertical: [f32; 4],
    pub cam_forward: [f32; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
    pub tri_bounds_min: [f32; 4],
    pub tri_bounds_max: [f32; 4],
    pub grid_min: [f32; 4],
    pub grid_max: [f32; 4],
    pub grid_cell_sz: [f32; 4],
    pub grid_inv_cell: [f32; 4],
    pub grid_dims: [u32; 4],
    pub image_size: [u32; 2],
    pub sample_index: u32,
    pub samples_per_dispatch: u32,
    pub total_samples: u32,
    pub tonemapper: u32,
    pub alias_size: [u32; 2],
    pub aperture_radius: f32,
    pub focus_distance: f32,
    pub exposure: f32,
    pub env_rot_cos: f32,
    pub env_rot_sin: f32,
    pub _pad0: u32,
    pub _pad1: u32,
    pub _pad2: u32,
    pub lights: [MetalLight; MAX_METAL_LIGHTS],
    pub giant_spheres: [[f32; 4]; MAX_GIANT_SPHERES],
    pub direct_quads: [MetalSphereQuad; MAX_DIRECT_QUADS],
    pub direct_tris: [MetalDirectTri; MAX_DIRECT_TRIS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalSphereShade {
    pub center: [f32; 3],
    pub inv_radius: f32,
    pub material_index: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalTriShading {
    pub n0: [u16; 3],
    pub material_index: u16,
    pub n1: [u16; 3],
    pub has_normals: u16,
    pub n2: [u16; 3],
    pub _pad: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalMaterial {
    pub albedo_roughness: [u16; 4],
    pub emission_ior: [u16; 4],
    pub checker_scale: [u16; 4],
    pub meta: [u16; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MetalEnvAlias {
    pub accept_prob_u16: u16,
    pub alias_idx: u16,
    pub pmf_scaled: u16,
    pub alias_pmf_scaled: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    pub has_tris: bool,
    pub has_grid: bool,
    pub grid_2d: bool,
    pub grid_has_tris: bool,
    pub giant_spheres: u32,
    pub direct_quads: u32,
    pub direct_tris: u32,
    pub has_env_map: bool,
    pub light_count: u32,
    pub has_dof: bool,
    pub has_checker: bool,
    pub has_dielectric: bool,
    pub has_glossy: bool,
    pub has_specular: bool,
    pub max_bounces: u32,
    pub giant_opaque: bool,
    pub simd_pool: bool,
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    #[test]
    fn metal_struct_sizes_and_offsets_match_shader_abi() {
        assert_eq!(size_of::<MetalLight>(), 32);
        assert_eq!(offset_of!(MetalLight, emission), 16);
        assert_eq!(offset_of!(MetalLight, sphere_index), 28);

        assert_eq!(size_of::<MetalSphereQuad>(), 64);
        assert_eq!(offset_of!(MetalSphereQuad, r_sq), 48);

        assert_eq!(size_of::<MetalDirectTri>(), 64);
        assert_eq!(offset_of!(MetalDirectTri, e1), 16);
        assert_eq!(offset_of!(MetalDirectTri, e2), 32);
        assert_eq!(offset_of!(MetalDirectTri, normal), 48);

        assert_eq!(size_of::<MetalSphereShade>(), 24);
        assert_eq!(offset_of!(MetalSphereShade, material_index), 16);

        assert_eq!(size_of::<MetalTriShading>(), 24);
        assert_eq!(offset_of!(MetalTriShading, n1), 8);
        assert_eq!(offset_of!(MetalTriShading, n2), 16);

        assert_eq!(size_of::<MetalMaterial>(), 32);
        assert_eq!(offset_of!(MetalMaterial, meta), 24);

        assert_eq!(size_of::<MetalEnvAlias>(), 8);
        assert_eq!(offset_of!(MetalEnvAlias, pmf_scaled), 4);
        assert_eq!(offset_of!(MetalEnvAlias, alias_pmf_scaled), 6);

        // Metal setBytes inline uniform buffer limit is 4096 bytes.
        assert!(size_of::<MetalUniforms>() <= 4096);
        assert_eq!(offset_of!(MetalUniforms, lights), 288);
    }
}
