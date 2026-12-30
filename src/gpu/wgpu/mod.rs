pub mod scene_upload;
pub mod types;

use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use bytemuck::Zeroable;
use eframe::egui;
use eframe::egui_wgpu;
use eframe::wgpu;

use crate::core::scene::Scene;
use crate::core::tonemapping::ToneMapper;

use super::{f32_to_f16, PathTracerBackend, RenderDispatch, MAX_SAMPLES};
use types::{GpuLight, GpuUniforms, MAX_GPU_LIGHTS};

pub struct WgpuPathTracer {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    trace_pipeline: wgpu::ComputePipeline,
    tonemap_pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: Option<wgpu::BindGroup>,
    uniform_buffer: wgpu::Buffer,
    accumulation_buffer: wgpu::Buffer,
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,
    egui_texture_id: Option<egui::TextureId>,
    _env_texture: wgpu::Texture,
    env_view: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
    width: u32,
    height: u32,
    sample_count: u32,
    env_map_size: [u32; 2],
    has_env_map: bool,
    env_rotation: f32,
    light_count: u32,
    lights: [GpuLight; MAX_GPU_LIGHTS],
}

impl WgpuPathTracer {
    pub fn new(
        render_state: &egui_wgpu::RenderState,
        width: u32,
        height: u32,
    ) -> anyhow::Result<Self> {
        let device = Arc::new(render_state.device.clone());
        let queue = Arc::new(render_state.queue.clone());
        let mut tracer = Self::from_device(
            device.clone(),
            queue,
            width,
            height,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );

        let output_srgb_view = tracer
            .output_texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
                usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
                ..Default::default()
            });
        let egui_texture_id = render_state.renderer.write().register_native_texture(
            &device,
            &output_srgb_view,
            wgpu::FilterMode::Linear,
        );
        tracer.egui_texture_id = Some(egui_texture_id);
        Ok(tracer)
    }

    pub fn new_headless(width: u32, height: u32) -> anyhow::Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| anyhow::anyhow!("No compatible GPU adapter found"))?;

        let (device, queue) = block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("pathtracer_headless_device"),
                required_features: wgpu::Features::default(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        ))
        .map_err(|e| anyhow::anyhow!("Failed to request GPU device: {}", e))?;

        Ok(Self::from_device(
            Arc::new(device),
            Arc::new(queue),
            width,
            height,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        ))
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn output_texture(&self) -> &wgpu::Texture {
        &self.output_texture
    }

    fn from_device(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        width: u32,
        height: u32,
        output_usage: wgpu::TextureUsages,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pathtracer"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../../assets/shaders/pathtracer.wgsl").into(),
            ),
        });

        let bind_group_layout = create_bind_group_layout(&device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pathtracer_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let trace_pipeline =
            create_compute_pipeline(&device, &pipeline_layout, &shader, "trace_main");
        let tonemap_pipeline =
            create_compute_pipeline(&device, &pipeline_layout, &shader, "tonemap_main");

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: size_of::<GpuUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let accumulation_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("accumulation"),
            size: (width * height) as u64 * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("output"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: output_usage,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
        });
        let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8Unorm),
            ..Default::default()
        });

        let (_env_texture, env_view) =
            create_env_texture(&device, &queue, &[[0.0, 0.0, 0.0, 1.0]], 1, 1);
        let env_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("env_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        WgpuPathTracer {
            device,
            queue,
            trace_pipeline,
            tonemap_pipeline,
            bind_group_layout,
            bind_group: None,
            uniform_buffer,
            accumulation_buffer,
            output_texture,
            output_view,
            egui_texture_id: None,
            _env_texture,
            env_view,
            env_sampler,
            width,
            height,
            sample_count: 0,
            env_map_size: [1, 1],
            has_env_map: false,
            env_rotation: 0.0,
            light_count: 0,
            lights: [GpuLight::zeroed(); MAX_GPU_LIGHTS],
        }
    }

    fn dispatch_pipeline(&self, pipeline: &wgpu::ComputePipeline, label: &str) {
        let Some(ref bind_group) = self.bind_group else {
            return;
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.dispatch_workgroups(self.width.div_ceil(8), self.height.div_ceil(8), 1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
    }
}

impl PathTracerBackend for WgpuPathTracer {
    fn backend_name(&self) -> &str {
        "GPU (wgpu/WGSL)"
    }

    fn upload_scene(&mut self, scene: &Scene) -> anyhow::Result<()> {
        let data = scene_upload::upload_scene(scene);

        let spheres_buf = create_storage_buffer(&self.device, "spheres", &data.spheres);
        let tri_geom_buf = create_storage_buffer(&self.device, "tri_geom", &data.tri_geom);
        let tri_normals_buf = create_storage_buffer(&self.device, "tri_normals", &data.tri_normals);
        let materials_buf = create_storage_buffer(&self.device, "materials", &data.materials);
        let bvh_nodes_buf = create_storage_buffer(&self.device, "bvh_nodes", &data.bvh_nodes);
        let prim_refs_buf = create_storage_buffer(&self.device, "prim_refs", &data.prim_refs);
        let env_alias_buf = create_storage_buffer(&self.device, "env_alias", &data.env_alias);

        let (env_texture, env_view) = create_env_texture(
            &self.device,
            &self.queue,
            &data.env_map.pixels,
            data.env_map.width,
            data.env_map.height,
        );
        self._env_texture = env_texture;
        self.env_view = env_view;
        self.env_map_size = [data.env_map.alias_width, data.env_map.alias_height];
        self.has_env_map = data.env_map.has_env_map;
        self.env_rotation = scene.env_rotation;
        self.light_count = data.lights.len().min(MAX_GPU_LIGHTS) as u32;
        self.lights = [GpuLight::zeroed(); MAX_GPU_LIGHTS];
        for (i, l) in data.lights.iter().take(MAX_GPU_LIGHTS).enumerate() {
            self.lights[i] = *l;
        }

        self.bind_group = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pathtracer_bind_group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: spheres_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: tri_geom_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: materials_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: bvh_nodes_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: prim_refs_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: self.accumulation_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&self.output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&self.env_view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::Sampler(&self.env_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: tri_normals_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: env_alias_buf.as_entire_binding(),
                },
            ],
        }));

        self.reset();
        Ok(())
    }

    fn render_dispatch(&mut self, params: &RenderDispatch<'_>) -> u32 {
        let remaining = MAX_SAMPLES.saturating_sub(self.sample_count);
        let batch = params.samples.min(remaining);
        if self.bind_group.is_none() || batch == 0 {
            return 0;
        }

        let camera = params.camera;
        let uniforms = GpuUniforms {
            camera_pos: [camera.position.x, camera.position.y, camera.position.z, 0.0],
            camera_forward: [camera.forward.x, camera.forward.y, camera.forward.z, 0.0],
            camera_right: [camera.right.x, camera.right.y, camera.right.z, 0.0],
            camera_up: [camera.up.x, camera.up.y, camera.up.z, 0.0],
            image_size: [self.width, self.height],
            sample_index: self.sample_count,
            samples_per_dispatch: batch,
            max_bounces: params.max_bounces,
            tonemapper: params.tonemapper.id(),
            total_samples: self.sample_count + batch,
            light_count: self.light_count,
            fov: camera.fov_radians,
            aperture_radius: camera.aperture_radius,
            focus_distance: camera.focus_distance,
            exposure: params.exposure,
            env_map_size: self.env_map_size,
            has_env_map: u32::from(self.has_env_map),
            env_rotation: self.env_rotation,
            lights: self.lights,
        };

        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
        self.dispatch_pipeline(&self.trace_pipeline, "pathtracer_trace_pass");

        if params.sync {
            self.wait_idle();
        }
        self.sample_count += batch;
        batch
    }

    fn retonemap(&self, exposure: f32, tonemapper: ToneMapper) {
        if self.bind_group.is_none() || self.sample_count == 0 {
            return;
        }

        let uniforms = GpuUniforms {
            camera_pos: [0.0; 4],
            camera_forward: [0.0; 4],
            camera_right: [0.0; 4],
            camera_up: [0.0; 4],
            image_size: [self.width, self.height],
            sample_index: self.sample_count,
            samples_per_dispatch: 0,
            max_bounces: 0,
            tonemapper: tonemapper.id(),
            total_samples: self.sample_count,
            light_count: self.light_count,
            fov: 0.0,
            aperture_radius: 0.0,
            focus_distance: 0.0,
            exposure,
            env_map_size: self.env_map_size,
            has_env_map: u32::from(self.has_env_map),
            env_rotation: self.env_rotation,
            lights: self.lights,
        };

        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
        self.dispatch_pipeline(&self.tonemap_pipeline, "pathtracer_tonemap_pass");
    }

    fn reset(&mut self) {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("reset_accumulation_encoder"),
            });
        encoder.clear_buffer(&self.accumulation_buffer, 0, None);
        self.queue.submit(std::iter::once(encoder.finish()));
        self.sample_count = 0;
    }

    fn wait_idle(&mut self) {
        self.device.poll(wgpu::Maintain::Wait);
    }

    fn readback_rgba(&mut self) -> anyhow::Result<Vec<u8>> {
        let padded_bytes_per_row = (self.width * 4).div_ceil(256) * 256;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded_bytes_per_row * self.height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback_encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = readback.slice(..);
        let map_result: Arc<Mutex<Option<Result<(), wgpu::BufferAsyncError>>>> =
            Arc::new(Mutex::new(None));
        let map_result_cb = map_result.clone();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            if let Ok(mut guard) = map_result_cb.lock() {
                *guard = Some(res);
            }
        });

        loop {
            self.device.poll(wgpu::Maintain::Wait);
            let done = map_result
                .lock()
                .map_err(|_| anyhow::anyhow!("Readback lock poisoned"))?
                .take();
            if let Some(res) = done {
                res.map_err(|e| anyhow::anyhow!("Failed to map GPU readback buffer: {}", e))?;
                break;
            }
        }

        let mapped = slice.get_mapped_range();
        let row_bytes = (self.width * 4) as usize;
        let mut rgba = Vec::with_capacity(row_bytes * self.height as usize);
        for y in 0..self.height as usize {
            let start = y * padded_bytes_per_row as usize;
            rgba.extend_from_slice(&mapped[start..start + row_bytes]);
        }
        drop(mapped);
        readback.unmap();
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

fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("pathtracer_bind_group_layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            storage_buffer_entry(1, true),
            storage_buffer_entry(2, true),
            storage_buffer_entry(3, true),
            storage_buffer_entry(4, true),
            storage_buffer_entry(5, true),
            storage_buffer_entry(6, false),
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 8,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            storage_buffer_entry(10, true),
            storage_buffer_entry(11, true),
        ],
    })
}

fn create_compute_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_point: &str,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry_point),
        layout: Some(layout),
        module: shader,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn block_on<F: Future>(fut: F) -> F::Output {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut fut = pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn storage_buffer_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn create_storage_buffer<T: bytemuck::Pod>(
    device: &wgpu::Device,
    label: &str,
    data: &[T],
) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;

    if data.is_empty() {
        return device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size_of::<T>().max(16) as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
    }

    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn create_env_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("env_map"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let f16_data: Vec<u16> = pixels
        .iter()
        .flat_map(|p| p.iter().map(|&v| f32_to_f16(v)))
        .collect();

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(&f16_data),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 8),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    let view = texture.create_view(&Default::default());
    (texture, view)
}
