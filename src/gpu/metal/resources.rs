use std::ffi::c_void;

use bytemuck::Pod;
use metal::*;

use crate::core::environment::EnvironmentMap;

use super::types::ENV_CUBE_SIZE;
use crate::gpu::f32_to_f16;

/// Batches multiple `StorageModePrivate` uploads into a single Metal command buffer and sync.
pub struct PrivateBufferBatch<'a> {
    device: &'a DeviceRef,
    staging: Vec<(Buffer, Buffer, u64)>,
}

impl<'a> PrivateBufferBatch<'a> {
    pub fn new(device: &'a DeviceRef) -> Self {
        PrivateBufferBatch {
            device,
            staging: Vec::new(),
        }
    }

    pub fn stage<T: Pod>(&mut self, data: &[T]) -> Buffer {
        if data.is_empty() {
            return self.device.new_buffer(
                size_of::<T>().max(16) as u64,
                MTLResourceOptions::StorageModePrivate,
            );
        }
        let bytes = bytemuck::cast_slice::<T, u8>(data);
        let len = bytes.len() as u64;
        let staging = self.device.new_buffer_with_data(
            bytes.as_ptr() as *const c_void,
            len,
            MTLResourceOptions::StorageModeShared,
        );
        let private = self
            .device
            .new_buffer(len, MTLResourceOptions::StorageModePrivate);
        self.staging.push((staging, private.clone(), len));
        private
    }

    pub fn commit_and_wait(self, queue: &CommandQueueRef) {
        if self.staging.is_empty() {
            return;
        }
        let cmd = queue.new_command_buffer();
        let blit = cmd.new_blit_command_encoder();
        for (src, dst, len) in &self.staging {
            blit.copy_from_buffer(src, 0, dst, 0, *len);
        }
        blit.end_encoding();
        cmd.commit();
        cmd.wait_until_completed();
    }
}

pub fn make_shared_buffer<T: Pod>(device: &DeviceRef, data: &[T]) -> Buffer {
    if data.is_empty() {
        return device.new_buffer(
            size_of::<T>().max(16) as u64,
            MTLResourceOptions::StorageModeShared,
        );
    }
    let bytes = bytemuck::cast_slice::<T, u8>(data);
    device.new_buffer_with_data(
        bytes.as_ptr() as *const c_void,
        bytes.len() as u64,
        MTLResourceOptions::StorageModeShared,
    )
}

pub fn create_dummy_cubemap(device: &DeviceRef) -> Texture {
    let desc = TextureDescriptor::new();
    desc.set_texture_type(MTLTextureType::Cube);
    desc.set_pixel_format(MTLPixelFormat::RGBA16Float);
    desc.set_width(1);
    desc.set_height(1);
    desc.set_mipmap_level_count(1);
    desc.set_storage_mode(MTLStorageMode::Private);
    desc.set_usage(MTLTextureUsage::ShaderRead);
    device.new_texture(&desc)
}

pub fn build_env_cubemap(
    device: &DeviceRef,
    queue: &CommandQueueRef,
    pipeline: &ComputePipelineStateRef,
    sampler: &SamplerStateRef,
    env: &EnvironmentMap,
) -> Texture {
    let (w, h, pixels) = env.as_raw_data();
    let f16_pixels: Vec<u16> = pixels
        .iter()
        .flat_map(|c| {
            [
                f32_to_f16(c.r()),
                f32_to_f16(c.g()),
                f32_to_f16(c.b()),
                f32_to_f16(1.0),
            ]
        })
        .collect();

    let eq_desc = TextureDescriptor::new();
    eq_desc.set_texture_type(MTLTextureType::D2);
    eq_desc.set_pixel_format(MTLPixelFormat::RGBA16Float);
    eq_desc.set_width(w as u64);
    eq_desc.set_height(h as u64);
    eq_desc.set_mipmap_level_count(1);
    eq_desc.set_storage_mode(MTLStorageMode::Shared);
    eq_desc.set_usage(MTLTextureUsage::ShaderRead);
    let eq_tex = device.new_texture(&eq_desc);
    eq_tex.replace_region(
        MTLRegion::new_2d(0, 0, w as u64, h as u64),
        0,
        f16_pixels.as_ptr() as *const c_void,
        (w * 8) as u64,
    );

    let cube_desc = TextureDescriptor::new();
    cube_desc.set_texture_type(MTLTextureType::Cube);
    cube_desc.set_pixel_format(MTLPixelFormat::RGBA16Float);
    cube_desc.set_width(ENV_CUBE_SIZE as u64);
    cube_desc.set_height(ENV_CUBE_SIZE as u64);
    cube_desc.set_mipmap_level_count(1);
    cube_desc.set_storage_mode(MTLStorageMode::Private);
    cube_desc.set_usage(
        MTLTextureUsage::ShaderRead
            | MTLTextureUsage::ShaderWrite
            | MTLTextureUsage::PixelFormatView,
    );
    let cube = device.new_texture(&cube_desc);
    let cube_array_view = cube.new_texture_view_from_slice(
        MTLPixelFormat::RGBA16Float,
        MTLTextureType::D2Array,
        NSRange::new(0, 1),
        NSRange::new(0, 6),
    );

    let cmd = queue.new_command_buffer();
    let enc = cmd.new_compute_command_encoder();
    enc.set_compute_pipeline_state(pipeline);
    enc.set_texture(0, Some(&eq_tex));
    enc.set_texture(1, Some(&cube_array_view));
    enc.set_sampler_state(0, Some(sampler));
    let tg = MTLSize::new(16, 16, 1);
    let grid = MTLSize::new(
        ENV_CUBE_SIZE.div_ceil(16) as u64,
        ENV_CUBE_SIZE.div_ceil(16) as u64,
        6,
    );
    enc.dispatch_thread_groups(grid, tg);
    enc.end_encoding();
    cmd.commit();
    cmd.wait_until_completed();

    cube
}

pub fn build_compacted_triangle_blas(
    device: &DeviceRef,
    queue: &CommandQueueRef,
    vertices_buf: &BufferRef,
    triangle_count: usize,
) -> AccelerationStructure {
    let geom = AccelerationStructureTriangleGeometryDescriptor::descriptor();
    geom.set_vertex_buffer(Some(vertices_buf));
    geom.set_vertex_stride(12);
    geom.set_triangle_count(triangle_count as u64);
    geom.set_opaque(true);

    let accel_desc = PrimitiveAccelerationStructureDescriptor::descriptor();
    let geom_array = Array::<AccelerationStructureGeometryDescriptor>::from_slice(&[&geom]);
    accel_desc.set_geometry_descriptors(geom_array);

    build_and_compact_blas(device, queue, &accel_desc)
}

fn build_and_compact_blas(
    device: &DeviceRef,
    queue: &CommandQueueRef,
    accel_desc: &AccelerationStructureDescriptorRef,
) -> AccelerationStructure {
    let sizes = device.acceleration_structure_sizes_with_descriptor(accel_desc);
    let raw_accel = device.new_acceleration_structure_with_size(sizes.acceleration_structure_size);
    let scratch = device.new_buffer(
        sizes.build_scratch_buffer_size.max(256),
        MTLResourceOptions::StorageModePrivate,
    );
    let size_buf = device.new_buffer(4, MTLResourceOptions::StorageModeShared);

    let cmd1 = queue.new_command_buffer();
    let enc1 = cmd1.new_acceleration_structure_command_encoder();
    enc1.build_acceleration_structure(&raw_accel, accel_desc, &scratch, 0);
    enc1.write_compacted_acceleration_structure_size(&raw_accel, &size_buf, 0);
    enc1.end_encoding();
    cmd1.commit();
    cmd1.wait_until_completed();

    // SAFETY: `size_buf` is a 4-byte StorageModeShared Metal buffer (>=16B aligned) written
    // with a single u32 by `write_compacted_acceleration_structure_size` before `wait_until_completed`.
    let compacted_size = unsafe { *(size_buf.contents() as *const u32) } as u64;
    if compacted_size == 0 || compacted_size >= sizes.acceleration_structure_size {
        return raw_accel;
    }

    let compacted = device.new_acceleration_structure_with_size(compacted_size);
    let cmd2 = queue.new_command_buffer();
    let enc2 = cmd2.new_acceleration_structure_command_encoder();
    enc2.copy_and_compact_acceleration_structure(&raw_accel, &compacted);
    enc2.end_encoding();
    cmd2.commit();
    cmd2.wait_until_completed();

    compacted
}
