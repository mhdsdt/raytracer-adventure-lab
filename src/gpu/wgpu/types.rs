use bytemuck::{Pod, Zeroable};

pub const MAX_GPU_LIGHTS: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuLight {
    pub center_radius: [f32; 4],
    pub emission: [f32; 3],
    pub sphere_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuUniforms {
    pub camera_pos: [f32; 4],
    pub camera_forward: [f32; 4],
    pub camera_right: [f32; 4],
    pub camera_up: [f32; 4],
    pub image_size: [u32; 2],
    pub sample_index: u32,
    pub samples_per_dispatch: u32,
    pub max_bounces: u32,
    pub tonemapper: u32,
    pub total_samples: u32,
    pub light_count: u32,
    pub fov: f32,
    pub aperture_radius: f32,
    pub focus_distance: f32,
    pub exposure: f32,
    pub env_map_size: [u32; 2],
    pub has_env_map: u32,
    pub env_rotation: f32,
    pub lights: [GpuLight; MAX_GPU_LIGHTS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuSphere {
    pub center_radius: [f32; 4],
    pub material_index: u32,
    pub _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuTriGeom {
    pub v0: [f32; 3],
    pub material_index: u32,
    pub e1: [f32; 3],
    pub has_normals: u32,
    pub e2: [f32; 3],
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuTriNormals {
    pub n0: [f32; 4],
    pub n1: [f32; 4],
    pub n2: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuMaterial {
    pub albedo: [f32; 3],
    pub material_type: u32,
    pub emission: [f32; 3],
    pub emission_intensity: f32,
    pub roughness: f32,
    pub ior: f32,
    pub checker_scale: f32,
    pub texture_type: u32,
    pub checker_color_b: [f32; 3],
    pub _pad: u32,
}

/// Leaf layout (`right_or_neg_count < 0`): top 2 bits of `left_or_first` encode
/// `0 = spheres[]`, `1 = tri_geom[]`, `2 = prim_refs[]`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuBvhNode {
    pub bbox_min: [f32; 3],
    pub left_or_first: u32,
    pub bbox_max: [f32; 3],
    pub right_or_neg_count: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuPrimRef {
    pub prim_type: u32,
    pub prim_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuEnvAlias {
    pub accept_prob: f32,
    pub alias: u32,
    pub pmf: f32,
    pub _pad: u32,
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    #[test]
    fn wgsl_struct_sizes_and_offsets_match_shader_abi() {
        assert_eq!(size_of::<GpuUniforms>(), 128 + MAX_GPU_LIGHTS * 32);
        assert_eq!(offset_of!(GpuUniforms, image_size), 64);
        assert_eq!(offset_of!(GpuUniforms, lights), 128);

        assert_eq!(size_of::<GpuSphere>(), 32);
        assert_eq!(offset_of!(GpuSphere, material_index), 16);

        assert_eq!(size_of::<GpuTriGeom>(), 48);
        assert_eq!(offset_of!(GpuTriGeom, e1), 16);
        assert_eq!(offset_of!(GpuTriGeom, e2), 32);

        assert_eq!(size_of::<GpuTriNormals>(), 48);
        assert_eq!(size_of::<GpuMaterial>(), 64);
        assert_eq!(offset_of!(GpuMaterial, emission), 16);
        assert_eq!(offset_of!(GpuMaterial, roughness), 32);
        assert_eq!(offset_of!(GpuMaterial, checker_color_b), 48);

        assert_eq!(size_of::<GpuBvhNode>(), 32);
        assert_eq!(offset_of!(GpuBvhNode, left_or_first), 12);
        assert_eq!(offset_of!(GpuBvhNode, bbox_max), 16);
        assert_eq!(offset_of!(GpuBvhNode, right_or_neg_count), 28);

        assert_eq!(size_of::<GpuPrimRef>(), 8);
        assert_eq!(size_of::<GpuLight>(), 32);
        assert_eq!(size_of::<GpuEnvAlias>(), 16);
    }
}
