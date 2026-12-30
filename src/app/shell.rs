use std::time::Instant;

use crate::core::camera::Camera;
use crate::core::scene::Scene;
use crate::core::tonemapping::ToneMapper;
use crate::gpu::{GpuPathTracer, PathTracerBackend, RenderDispatch};
use crate::scenes;

use super::cli::LaunchConfig;
use super::cpu_session::CpuRenderSession;
use super::export;
use super::gui::{self, GuiLaunchConfig};

const HEADLESS_BATCH_SIZE: u32 = 256;

pub fn run(config: LaunchConfig) -> anyhow::Result<()> {
    let scene = scenes::find_scene(&config.scene_id)
        .ok_or_else(|| anyhow::anyhow!("Scene '{}' not found", config.scene_id))?;

    if config.export_png.is_some() || config.benchmark.is_some() {
        if config.use_cpu {
            config.print_startup_summary(scene.object_count(), "CPU (Rayon)");
            return run_headless_cpu(config, scene);
        }
        return run_headless_gpu(config, scene);
    }

    let backend_label = if cfg!(target_os = "macos") {
        "GPU (Metal 3.1 HW RT)"
    } else {
        "GPU (wgpu/WGSL)"
    };
    config.print_startup_summary(scene.object_count(), backend_label);

    gui::run_windowed(
        scene,
        GuiLaunchConfig {
            scene_id: config.scene_id,
            initial_quality: config.initial_quality,
            tonemapper: config.tonemapper,
            width: config.width,
            height: config.height,
        },
    )
}

fn run_headless_gpu(config: LaunchConfig, scene: Scene) -> anyhow::Result<()> {
    let mut gpu = GpuPathTracer::new_headless(config.width, config.height)?;
    config.print_startup_summary(scene.object_count(), gpu.backend_name());
    gpu.upload_scene(&scene)?;
    gpu.wait_idle();

    let camera = scene.default_camera(config.width, config.height, 0.0);
    let max_bounces = config.initial_quality.to_render_profile().max_bounces;

    if let Some(ref path) = config.export_png {
        return run_gpu_export(
            &mut gpu,
            &camera,
            max_bounces,
            scene.exposure,
            config.tonemapper,
            config.samples,
            path,
        );
    }

    if let Some(num_samples) = config.benchmark {
        return run_gpu_benchmark(
            &mut gpu,
            &camera,
            max_bounces,
            scene.exposure,
            config.tonemapper,
            num_samples,
        );
    }

    Ok(())
}

fn run_gpu_benchmark<B: PathTracerBackend>(
    gpu: &mut B,
    camera: &Camera,
    max_bounces: u32,
    exposure: f32,
    tonemapper: ToneMapper,
    num_samples: u32,
) -> anyhow::Result<()> {
    let batch_size = HEADLESS_BATCH_SIZE.min(num_samples).max(1);

    // Warm up the specialized pipeline (including SIMD pool) and GPU clocks before timing.
    let warmup = RenderDispatch::headless_batch(
        camera,
        batch_size.min(64),
        max_bounces,
        exposure,
        tonemapper,
        true,
    );
    gpu.render_dispatch(&warmup);
    gpu.reset();

    println!(
        "GPU Benchmark: rendering {} samples (batch={})...",
        num_samples, batch_size
    );
    let start = Instant::now();
    let done = export::render_gpu_batches(
        gpu,
        camera,
        num_samples,
        batch_size,
        max_bounces,
        exposure,
        tonemapper,
    );

    let total = start.elapsed().as_secs_f32();
    let sps = done as f32 / total;
    println!(
        "Done (GPU): {} samples in {:.3}s = {:.1} spp/s ({:.2} ms/sample)",
        done,
        total,
        sps,
        (total * 1000.0) / done.max(1) as f32
    );

    Ok(())
}

fn run_gpu_export<B: PathTracerBackend>(
    gpu: &mut B,
    camera: &Camera,
    max_bounces: u32,
    exposure: f32,
    tonemapper: ToneMapper,
    num_samples: u32,
    path: &str,
) -> anyhow::Result<()> {
    let batch_size = HEADLESS_BATCH_SIZE.min(num_samples).max(1);
    println!("Headless GPU export: rendering {} samples...", num_samples);
    let start = Instant::now();

    export::render_gpu_batches(
        gpu,
        camera,
        num_samples,
        batch_size,
        max_bounces,
        exposure,
        tonemapper,
    );
    gpu.retonemap(exposure, tonemapper);

    let rgba = gpu.readback_rgba()?;
    export::save_rgba_png(path, &rgba, gpu.width(), gpu.height())?;

    println!(
        "Exported to '{}' ({:.2}s total)",
        path,
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn run_headless_cpu(config: LaunchConfig, scene: Scene) -> anyhow::Result<()> {
    let mut session = CpuRenderSession::new(
        scene,
        config.initial_quality,
        config.tonemapper,
        config.deterministic,
        config.width,
        config.height,
    );

    if let Some(ref path) = config.export_png {
        return run_cpu_export(&mut session, config.samples, path);
    }
    if let Some(num_samples) = config.benchmark {
        return run_cpu_benchmark(&mut session, num_samples);
    }
    Ok(())
}

fn run_cpu_benchmark(session: &mut CpuRenderSession, num_samples: u32) -> anyhow::Result<()> {
    println!("CPU Benchmark: rendering {} samples...", num_samples);
    let start = Instant::now();

    for i in 0..num_samples {
        let sample_start = Instant::now();
        session.render_step();
        let sample_ms = sample_start.elapsed().as_secs_f32() * 1000.0;

        if (i + 1) % 5 == 0 || i + 1 == num_samples {
            let elapsed = start.elapsed().as_secs_f32();
            let sps = (i + 1) as f32 / elapsed;
            println!(
                "  Sample {}/{} — {:.1}ms/sample, {:.1} spp/s ({:.2}s elapsed)",
                i + 1,
                num_samples,
                sample_ms,
                sps,
                elapsed
            );
        }
    }

    let total = start.elapsed().as_secs_f32();
    let sps = num_samples as f32 / total;
    println!(
        "Done (CPU): {} samples in {:.2}s = {:.1} spp/s ({:.2} ms/sample)",
        num_samples,
        total,
        sps,
        (total * 1000.0) / num_samples.max(1) as f32
    );

    Ok(())
}

fn run_cpu_export(
    session: &mut CpuRenderSession,
    num_samples: u32,
    path: &str,
) -> anyhow::Result<()> {
    println!("Headless CPU export: rendering {} samples...", num_samples);
    let start = Instant::now();

    for i in 0..num_samples {
        session.render_step();
        if (i + 1) % 10 == 0 || i + 1 == num_samples {
            let elapsed = start.elapsed().as_secs_f32();
            let sps = (i + 1) as f32 / elapsed;
            println!(
                "  Sample {}/{} — {:.1} spp/s ({:.2}s elapsed)",
                i + 1,
                num_samples,
                sps,
                elapsed
            );
        }
    }

    let rgb = session.tonemap_to_rgb();
    export::save_rgb_png(path, &rgb, session.width(), session.height())?;

    println!(
        "Exported to '{}' ({:.2}s total)",
        path,
        start.elapsed().as_secs_f32()
    );
    Ok(())
}
