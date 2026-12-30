pub mod grid;
pub mod oct_alias;
mod resources;
mod scene_builder;
pub mod types;

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::ffi::c_void;

use bytemuck::Zeroable;
use eframe::egui;
use eframe::egui_wgpu;
use eframe::wgpu;
use metal::*;

use crate::core::scene::Scene;
use crate::core::tonemapping::ToneMapper;

use super::{PathTracerBackend, RenderDispatch, MAX_SAMPLES};
use scene_builder::{build_scene_resources, SceneResources};
use types::*;

struct PipelineCache {
    library: Library,
    pipelines: HashMap<PipelineKey, ComputePipelineState>,
}

impl PipelineCache {
    fn new(library: Library) -> Self {
        PipelineCache {
            library,
            pipelines: HashMap::new(),
        }
    }

    fn get_or_build(
        &mut self,
        device: &DeviceRef,
        key: PipelineKey,
    ) -> anyhow::Result<&ComputePipelineState> {
        match self.pipelines.entry(key) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(slot) => {
                let pipeline = objc::rc::autoreleasepool(|| -> anyhow::Result<_> {
                    let constants = build_function_constants(key);
                    let fn_name = if key.simd_pool {
                        "trace_simd_pool"
                    } else {
                        "trace_main"
                    };
                    let trace_fn = self
                        .library
                        .get_function(fn_name, Some(constants))
                        .map_err(|e| anyhow::anyhow!("Metal specialization error: {}", e))?;

                    let desc = ComputePipelineDescriptor::new();
                    desc.set_compute_function(Some(&trace_fn));
                    desc.set_thread_group_size_is_multiple_of_thread_execution_width(true);
                    desc.set_max_call_stack_depth(0);

                    if let Some(bufs) = desc.buffers() {
                        for idx in [0u64, 1, 2, 3, 4, 5, 7, 9, 10, 11, 12] {
                            if let Some(bdesc) = bufs.object_at(idx) {
                                bdesc.set_mutability(MTLMutability::Immutable);
                            }
                        }
                    }

                    device
                        .new_compute_pipeline_state(&desc)
                        .map_err(|e| anyhow::anyhow!("Metal compute pipeline error: {}", e))
                })?;
                Ok(slot.insert(pipeline))
            }
        }
    }
}

pub struct MetalPathTracer {
    device: Device,
    queue: CommandQueue,
    tonemap_pipeline: ComputePipelineState,
    equirect_to_cube_pipeline: ComputePipelineState,
    pipeline_cache: PipelineCache,
    accumulation_buffer: Buffer,
    // Retains the underlying wgpu texture for zero-copy Metal HAL display interop.
    _wgpu_output_texture: Option<wgpu::Texture>,
    output_texture: Texture,
    egui_texture_id: Option<egui::TextureId>,
    env_sampler: SamplerState,
    scene_res: Option<SceneResources>,
    last_cmd_buf: Option<CommandBuffer>,
    width: u32,
    height: u32,
    sample_count: u32,
    env_rotation: f32,
    backend_label: String,
}

impl MetalPathTracer {
    pub fn new(
        render_state: &egui_wgpu::RenderState,
        width: u32,
        height: u32,
    ) -> anyhow::Result<Self> {
        let wgpu_output_texture = render_state
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("metal_rt_output"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
            });

        let output_srgb_view = wgpu_output_texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
            ..Default::default()
        });

        let egui_texture_id = render_state.renderer.write().register_native_texture(
            &render_state.device,
            &output_srgb_view,
            wgpu::FilterMode::Linear,
        );

        // SAFETY: `render_state.device` is live on macOS Metal backend; `.clone()` retains
        // an independent Objective-C reference to the underlying `MTLDevice`.
        let device = unsafe {
            render_state
                .device
                .as_hal::<wgpu_hal::api::Metal, _, _>(|hal_dev| {
                    hal_dev.map(|d| d.raw_device().lock().clone())
                })
        }
        .ok_or_else(|| anyhow::anyhow!("wgpu Metal HAL device unavailable on macOS"))?;

        // SAFETY: `wgpu_output_texture` is kept alive inside `_wgpu_output_texture` for the
        // entire lifetime of `MetalPathTracer`, and `.to_owned()` retains the `MTLTexture`.
        let output_texture = unsafe {
            wgpu_output_texture.as_hal::<wgpu_hal::api::Metal, _, _>(|hal_tex| {
                hal_tex.map(|t| t.raw_handle().to_owned())
            })
        }
        .ok_or_else(|| anyhow::anyhow!("wgpu Metal HAL texture unavailable on macOS"))?;

        Self::init_with_device(
            device,
            output_texture,
            Some(wgpu_output_texture),
            Some(egui_texture_id),
            width,
            height,
        )
    }

    pub fn new_headless(width: u32, height: u32) -> anyhow::Result<Self> {
        let device = Device::system_default()
            .ok_or_else(|| anyhow::anyhow!("No Metal GPU device available"))?;

        let tex_desc = TextureDescriptor::new();
        tex_desc.set_texture_type(MTLTextureType::D2);
        tex_desc.set_pixel_format(MTLPixelFormat::RGBA8Unorm);
        tex_desc.set_width(width as u64);
        tex_desc.set_height(height as u64);
        tex_desc.set_mipmap_level_count(1);
        tex_desc.set_storage_mode(MTLStorageMode::Shared);
        tex_desc.set_usage(MTLTextureUsage::ShaderWrite | MTLTextureUsage::ShaderRead);
        let output_texture = device.new_texture(&tex_desc);

        Self::init_with_device(device, output_texture, None, None, width, height)
    }

    fn init_with_device(
        device: Device,
        output_texture: Texture,
        wgpu_output_texture: Option<wgpu::Texture>,
        egui_texture_id: Option<egui::TextureId>,
        width: u32,
        height: u32,
    ) -> anyhow::Result<Self> {
        objc::rc::autoreleasepool(|| {
            let queue = device.new_command_queue();
            let backend_label = format!("Metal 3.1 HW RT ({})", device.name());

            let opts = CompileOptions::new();
            opts.set_language_version(MTLLanguageVersion::V3_1);
            opts.set_fast_math_enabled(true);

            let library = device
                .new_library_with_source(
                    include_str!("../../../assets/shaders/pathtracer.metal"),
                    &opts,
                )
                .map_err(|e| anyhow::anyhow!("Metal shader compile error: {}", e))?;

            let tonemap_pipeline = build_simple_pipeline(&device, &library, "tonemap_main")?;
            let equirect_to_cube_pipeline =
                build_simple_pipeline(&device, &library, "equirect_to_cube")?;

            let acc_size = (width as u64) * (height as u64) * 16;
            let accumulation_buffer =
                device.new_buffer(acc_size, MTLResourceOptions::StorageModePrivate);

            let sampler_desc = SamplerDescriptor::new();
            sampler_desc.set_min_filter(MTLSamplerMinMagFilter::Linear);
            sampler_desc.set_mag_filter(MTLSamplerMinMagFilter::Linear);
            sampler_desc.set_address_mode_s(MTLSamplerAddressMode::Repeat);
            sampler_desc.set_address_mode_t(MTLSamplerAddressMode::ClampToEdge);
            let env_sampler = device.new_sampler(&sampler_desc);

            Ok(MetalPathTracer {
                device,
                queue,
                tonemap_pipeline,
                equirect_to_cube_pipeline,
                pipeline_cache: PipelineCache::new(library),
                accumulation_buffer,
                _wgpu_output_texture: wgpu_output_texture,
                output_texture,
                egui_texture_id,
                env_sampler,
                scene_res: None,
                last_cmd_buf: None,
                width,
                height,
                sample_count: 0,
                env_rotation: 0.0,
                backend_label,
            })
        })
    }
}

impl PathTracerBackend for MetalPathTracer {
    fn backend_name(&self) -> &str {
        &self.backend_label
    }

    fn upload_scene(&mut self, scene: &Scene) -> anyhow::Result<()> {
        self.wait_idle();
        let res = objc::rc::autoreleasepool(|| {
            build_scene_resources(
                &self.device,
                &self.queue,
                &self.equirect_to_cube_pipeline,
                &self.env_sampler,
                scene,
            )
        })?;
        self.env_rotation = scene.env_rotation;
        self.scene_res = Some(res);
        self.reset();
        Ok(())
    }

    fn render_dispatch(&mut self, params: &RenderDispatch<'_>) -> u32 {
        let remaining = MAX_SAMPLES.saturating_sub(self.sample_count);
        let batch = params.samples.min(remaining);
        let Some(ref res) = self.scene_res else {
            return 0;
        };
        if batch == 0 {
            return 0;
        }

        let use_simd_pool = batch >= SIMD_POOL_MIN_BATCH;
        let key = res.pipeline_key(params.camera, params.max_bounces, use_simd_pool);
        let Ok(trace_pipeline) = self.pipeline_cache.get_or_build(&self.device, key) else {
            return 0;
        };

        let uniforms = res.build_uniforms(
            [self.width, self.height],
            params.camera,
            [self.sample_count, batch, self.sample_count + batch],
            params.exposure,
            self.env_rotation,
            params.tonemapper,
        );

        let cmd_buf_owned = objc::rc::autoreleasepool(|| {
            let cmd_buf = self.queue.new_command_buffer();
            let enc = cmd_buf.new_compute_command_encoder();

            enc.set_compute_pipeline_state(trace_pipeline);
            enc.set_bytes(
                0,
                size_of::<MetalUniforms>() as u64,
                &uniforms as *const MetalUniforms as *const c_void,
            );
            enc.set_buffer(1, Some(&res.grid_cell_spheres_buf), 0);
            enc.set_buffer(2, Some(&res.sphere_shade_buf), 0);
            enc.set_buffer(3, Some(&res.grid_cells_buf), 0);
            enc.set_buffer(4, Some(&res.tri_shading_buf), 0);
            enc.set_buffer(5, Some(&res.materials_buf), 0);
            enc.set_buffer(6, Some(&self.accumulation_buffer), 0);
            enc.set_buffer(7, Some(&res.env_alias_buf), 0);
            enc.set_buffer(9, Some(&res.grid_cell_ids_buf), 0);
            enc.set_buffer(10, Some(&res.grid_tris_buf), 0);
            enc.set_buffer(11, Some(&res.grid_tri_cells_buf), 0);
            enc.set_buffer(12, Some(&res.grid_tri_refs_buf), 0);

            if let Some(ref tri_accel) = res.tri_accel {
                enc.set_acceleration_structure(8, Some(tri_accel));
                enc.use_resource(tri_accel, MTLResourceUsage::Read);
            }

            enc.set_texture(0, Some(&res.env_cube));
            enc.set_sampler_state(0, Some(&self.env_sampler));

            if use_simd_pool {
                // 32x4 = 128 threads = 4 SIMD groups covering a 2x2 pixel quad.
                let tg_size = MTLSize::new(32, 4, 1);
                let grid_groups = MTLSize::new(
                    self.width.div_ceil(2) as u64,
                    self.height.div_ceil(2) as u64,
                    1,
                );
                enc.dispatch_thread_groups(grid_groups, tg_size);
            } else {
                let tg_size = MTLSize::new(8, 4, 1);
                let grid_groups = MTLSize::new(
                    self.width.div_ceil(8) as u64,
                    self.height.div_ceil(4) as u64,
                    1,
                );
                enc.dispatch_thread_groups(grid_groups, tg_size);
            }

            if params.update_display {
                encode_tonemap_pass(
                    enc,
                    &self.tonemap_pipeline,
                    &uniforms,
                    &self.accumulation_buffer,
                    &self.output_texture,
                    self.width,
                    self.height,
                );
            }

            enc.end_encoding();
            cmd_buf.commit();
            if params.sync {
                cmd_buf.wait_until_completed();
                None
            } else {
                Some(cmd_buf.to_owned())
            }
        });

        self.last_cmd_buf = cmd_buf_owned;
        self.sample_count += batch;
        batch
    }

    fn retonemap(&self, exposure: f32, tonemapper: ToneMapper) {
        if self.scene_res.is_none() || self.sample_count == 0 {
            return;
        }
        let uniforms = MetalUniforms {
            cam_pos: [0.0; 4],
            cam_lower_left: [0.0; 4],
            cam_horizontal: [0.0; 4],
            cam_vertical: [0.0; 4],
            cam_forward: [0.0; 4],
            cam_right: [0.0; 4],
            cam_up: [0.0; 4],
            tri_bounds_min: [0.0; 4],
            tri_bounds_max: [0.0; 4],
            grid_min: [0.0; 4],
            grid_max: [0.0; 4],
            grid_cell_sz: [1.0; 4],
            grid_inv_cell: [1.0; 4],
            grid_dims: [1, 1, 1, 0],
            image_size: [self.width, self.height],
            sample_index: self.sample_count,
            samples_per_dispatch: 0,
            total_samples: self.sample_count,
            tonemapper: tonemapper.id(),
            alias_size: [1, 1],
            aperture_radius: 0.0,
            focus_distance: 0.0,
            exposure,
            env_rot_cos: 1.0,
            env_rot_sin: 0.0,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
            lights: [MetalLight::zeroed(); MAX_METAL_LIGHTS],
            giant_spheres: [[0.0; 4]; MAX_GIANT_SPHERES],
            direct_quads: [MetalSphereQuad::empty(); MAX_DIRECT_QUADS],
            direct_tris: [MetalDirectTri::zeroed(); MAX_DIRECT_TRIS],
        };

        objc::rc::autoreleasepool(|| {
            let cmd_buf = self.queue.new_command_buffer();
            let enc = cmd_buf.new_compute_command_encoder();
            encode_tonemap_pass(
                enc,
                &self.tonemap_pipeline,
                &uniforms,
                &self.accumulation_buffer,
                &self.output_texture,
                self.width,
                self.height,
            );
            enc.end_encoding();
            cmd_buf.commit();
            cmd_buf.wait_until_completed();
        });
    }

    fn reset(&mut self) {
        self.wait_idle();
        objc::rc::autoreleasepool(|| {
            let cmd_buf = self.queue.new_command_buffer();
            let blit = cmd_buf.new_blit_command_encoder();
            blit.fill_buffer(
                &self.accumulation_buffer,
                NSRange::new(0, self.accumulation_buffer.length()),
                0,
            );
            blit.end_encoding();
            cmd_buf.commit();
            cmd_buf.wait_until_completed();
        });
        self.sample_count = 0;
    }

    fn wait_idle(&mut self) {
        if let Some(cmd_buf) = self.last_cmd_buf.take() {
            cmd_buf.wait_until_completed();
        }
    }

    fn readback_rgba(&mut self) -> anyhow::Result<Vec<u8>> {
        self.wait_idle();
        let row_bytes = (self.width * 4) as usize;
        let mut rgba = vec![0u8; row_bytes * self.height as usize];

        objc::rc::autoreleasepool(|| {
            if self.output_texture.storage_mode() == MTLStorageMode::Shared {
                let region = MTLRegion::new_2d(0, 0, self.width as u64, self.height as u64);
                self.output_texture.get_bytes(
                    rgba.as_mut_ptr() as *mut c_void,
                    row_bytes as u64,
                    region,
                    0,
                );
            } else {
                let aligned_row = row_bytes.div_ceil(256) * 256;
                let total_bytes = aligned_row * self.height as usize;
                let buf = self
                    .device
                    .new_buffer(total_bytes as u64, MTLResourceOptions::StorageModeShared);
                let cmd_buf = self.queue.new_command_buffer();
                let blit = cmd_buf.new_blit_command_encoder();
                blit.copy_from_texture_to_buffer(
                    &self.output_texture,
                    0,
                    0,
                    MTLOrigin { x: 0, y: 0, z: 0 },
                    MTLSize::new(self.width as u64, self.height as u64, 1),
                    &buf,
                    0,
                    aligned_row as u64,
                    0,
                    MTLBlitOption::None,
                );
                blit.end_encoding();
                cmd_buf.commit();
                cmd_buf.wait_until_completed();

                // SAFETY: `buf` is StorageModeShared with size `total_bytes`, and the texture
                // blit completed synchronously before reading.
                let src =
                    unsafe { std::slice::from_raw_parts(buf.contents() as *const u8, total_bytes) };
                for y in 0..self.height as usize {
                    rgba[y * row_bytes..(y + 1) * row_bytes]
                        .copy_from_slice(&src[y * aligned_row..y * aligned_row + row_bytes]);
                }
            }
        });

        Ok(rgba)
    }

    fn set_env_rotation(&mut self, radians: f32) {
        self.env_rotation = radians;
    }

    fn sample_count(&self) -> u32 {
        self.sample_count
    }

    fn texture_id(&self) -> Option<egui::TextureId> {
        self.egui_texture_id
    }

    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }
}

fn build_simple_pipeline(
    device: &DeviceRef,
    library: &LibraryRef,
    fn_name: &str,
) -> anyhow::Result<ComputePipelineState> {
    let func = library
        .get_function(fn_name, None)
        .map_err(|e| anyhow::anyhow!("Metal function '{}' error: {}", fn_name, e))?;
    let desc = ComputePipelineDescriptor::new();
    desc.set_compute_function(Some(&func));
    desc.set_thread_group_size_is_multiple_of_thread_execution_width(true);
    device
        .new_compute_pipeline_state(&desc)
        .map_err(|e| anyhow::anyhow!("Metal pipeline '{}' error: {}", fn_name, e))
}

fn build_function_constants(key: PipelineKey) -> FunctionConstantValues {
    let constants = FunctionConstantValues::new();
    let set_bool = |idx: u64, val: bool| {
        let v = u8::from(val);
        constants.set_constant_value_at_index(
            &v as *const u8 as *const c_void,
            MTLDataType::Bool,
            idx,
        );
    };
    let set_u32 = |idx: u64, val: u32| {
        constants.set_constant_value_at_index(
            &val as *const u32 as *const c_void,
            MTLDataType::UInt,
            idx,
        );
    };

    set_bool(FC_HAS_TRIS, key.has_tris);
    set_bool(FC_HAS_GRID, key.has_grid);
    set_bool(FC_GRID_2D, key.grid_2d);
    set_bool(FC_GRID_HAS_TRIS, key.grid_has_tris);
    set_u32(FC_GIANT_SPHERES, key.giant_spheres);
    set_u32(FC_DIRECT_QUADS, key.direct_quads);
    set_bool(FC_HAS_ENV_MAP, key.has_env_map);
    set_u32(FC_LIGHT_COUNT, key.light_count);
    set_bool(FC_HAS_DOF, key.has_dof);
    set_bool(FC_HAS_CHECKER, key.has_checker);
    set_bool(FC_HAS_DIELECTRIC, key.has_dielectric);
    set_bool(FC_HAS_GLOSSY, key.has_glossy);
    set_bool(FC_HAS_SPECULAR, key.has_specular);
    set_u32(FC_MAX_BOUNCES, key.max_bounces);
    set_u32(FC_DIRECT_TRIS, key.direct_tris);
    set_bool(FC_GIANT_OPAQUE, key.giant_opaque);
    constants
}

fn encode_tonemap_pass(
    enc: &ComputeCommandEncoderRef,
    pipeline: &ComputePipelineStateRef,
    uniforms: &MetalUniforms,
    accumulation: &BufferRef,
    output_texture: &TextureRef,
    width: u32,
    height: u32,
) {
    enc.set_compute_pipeline_state(pipeline);
    enc.set_bytes(
        0,
        size_of::<MetalUniforms>() as u64,
        uniforms as *const MetalUniforms as *const c_void,
    );
    enc.set_buffer(6, Some(accumulation), 0);
    enc.set_texture(0, Some(output_texture));
    let tg = MTLSize::new(8, 4, 1);
    let grid = MTLSize::new(width.div_ceil(8) as u64, height.div_ceil(4) as u64, 1);
    enc.dispatch_thread_groups(grid, tg);
}
