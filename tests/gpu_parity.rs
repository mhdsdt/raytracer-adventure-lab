use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::wgpu;

use raytracer_adventure_lab::core::buffer::AccumulationBuffer;
use raytracer_adventure_lab::core::material::Material;
use raytracer_adventure_lab::core::math::{Color, Vec3};
use raytracer_adventure_lab::core::renderer::{self, RenderProfile};
use raytracer_adventure_lab::core::scene::{CameraPreset, Scene, SceneBuilder};
use raytracer_adventure_lab::core::texture::Texture;
use raytracer_adventure_lab::core::tonemapping::{self, ToneMapper};
use raytracer_adventure_lab::gpu::{PathTracerBackend, WgpuPathTracer};
use raytracer_adventure_lab::scenes;

#[cfg(target_os = "macos")]
use raytracer_adventure_lab::gpu::MetalPathTracer;

fn make_single_sphere_scene() -> Scene {
    let mut b = SceneBuilder::new("Single Sphere");
    let red = b.add_material(Material::Diffuse {
        albedo: Texture::solid(Color::rgb(0.8, 0.2, 0.2)),
    });
    b.add_sphere(Vec3::ZERO, 1.0, red).add_camera(CameraPreset {
        name: "Front",
        position: Vec3::new(0.0, 0.0, 4.0),
        target: Vec3::ZERO,
        vfov_degrees: 45.0,
        focus_distance: 4.0,
    });
    b.build()
}

fn assert_all_scenes_and_retonemap<B: PathTracerBackend>(
    gpu: &mut B,
    batches: &[u32],
) -> anyhow::Result<()> {
    let width = gpu.width();
    let height = gpu.height();
    let expected_samples: u32 = batches.iter().sum();

    let mut test_scenes: Vec<(&str, Scene)> = Vec::new();
    for id in scenes::scene_ids() {
        let scene = scenes::find_scene(id)
            .ok_or_else(|| anyhow::anyhow!("Registered scene '{}' missing", id))?;
        test_scenes.push((id, scene));
    }
    test_scenes.push(("single_sphere", make_single_sphere_scene()));

    for (scene_id, scene) in test_scenes {
        gpu.upload_scene(&scene)?;
        let cam = scene.default_camera(width, height, 0.0);

        for &batch in batches {
            let dispatched =
                gpu.render_samples(&cam, batch, 8, scene.exposure, ToneMapper::AcesFilmic);
            assert_eq!(dispatched, batch);
        }
        assert_eq!(gpu.sample_count(), expected_samples);

        let rgba = gpu.readback_rgba()?;
        assert!(
            rgba.chunks_exact(4)
                .any(|p| p[0] > 10 || p[1] > 10 || p[2] > 10),
            "{}: scene '{}' rendered completely black",
            gpu.backend_name(),
            scene_id
        );

        if scene_id == "single_sphere" {
            let cx = (width / 2) as usize;
            let cy = (height / 2) as usize;
            let idx = (cy * width as usize + cx) * 4;
            assert!(
                rgba[idx] > rgba[idx + 2],
                "single_sphere center should be reddish, got {:?}",
                &rgba[idx..idx + 4]
            );

            let mean_low: f32 =
                rgba.chunks_exact(4).map(|p| p[0] as f32).sum::<f32>() / (width * height) as f32;
            gpu.retonemap(scene.exposure * 2.5, ToneMapper::AcesFilmic);
            assert_eq!(gpu.sample_count(), expected_samples);

            let rgba_bright = gpu.readback_rgba()?;
            let mean_high: f32 = rgba_bright
                .chunks_exact(4)
                .map(|p| p[0] as f32)
                .sum::<f32>()
                / (width * height) as f32;
            assert!(
                mean_high > mean_low + 10.0,
                "retonemap with higher exposure should brighten image ({} vs {})",
                mean_high,
                mean_low
            );
        }
    }

    Ok(())
}

fn assert_cpu_gpu_radiance_parity<B: PathTracerBackend>(
    gpu: &mut B,
    scene_ids: &[&str],
    samples: u32,
    tolerance: f64,
) -> anyhow::Result<()> {
    let width = gpu.width();
    let height = gpu.height();

    for &scene_id in scene_ids {
        let scene = scenes::find_scene(scene_id)
            .ok_or_else(|| anyhow::anyhow!("Scene '{}' missing", scene_id))?;
        let cam = scene.default_camera(width, height, 0.0);

        gpu.upload_scene(&scene)?;
        gpu.render_samples(&cam, samples, 8, scene.exposure, ToneMapper::AcesFilmic);
        let gpu_rgba = gpu.readback_rgba()?;

        let mut acc = AccumulationBuffer::new(width, height);
        let profile = RenderProfile { max_bounces: 8 };
        for s in 0..samples {
            renderer::render_sample_pass(&scene, &cam, &profile, &mut acc, s, true);
        }

        let mut gpu_mean = [0.0_f64; 3];
        let mut cpu_mean = [0.0_f64; 3];
        let n = (width * height) as f64;
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                gpu_mean[0] += gpu_rgba[i] as f64;
                gpu_mean[1] += gpu_rgba[i + 1] as f64;
                gpu_mean[2] += gpu_rgba[i + 2] as f64;

                let avg = acc.get_averaged_color(x, y);
                let px =
                    tonemapping::tonemap(avg, scene.exposure, ToneMapper::AcesFilmic).to_pixel();
                cpu_mean[0] += ((px >> 16) & 0xFF) as f64;
                cpu_mean[1] += ((px >> 8) & 0xFF) as f64;
                cpu_mean[2] += (px & 0xFF) as f64;
            }
        }
        for c in 0..3 {
            gpu_mean[c] /= n;
            cpu_mean[c] /= n;
            let diff = (gpu_mean[c] - cpu_mean[c]).abs();
            assert!(
                diff < tolerance,
                "{} vs CPU diverged on '{}' channel {}: GPU={:.2} vs CPU={:.2} (diff={:.2})",
                gpu.backend_name(),
                scene_id,
                c,
                gpu_mean[c],
                cpu_mean[c],
                diff
            );
        }
    }

    Ok(())
}

#[test]
fn wgpu_renders_all_scenes_and_retonemaps_without_validation_errors() -> anyhow::Result<()> {
    let mut gpu = WgpuPathTracer::new_headless(160, 90)?;
    let had_error = Arc::new(AtomicBool::new(false));
    let had_error_cb = had_error.clone();
    gpu.device().on_uncaptured_error(Box::new(move |err| {
        eprintln!("WGPU UNCAPTURED ERROR: {}", err);
        had_error_cb.store(true, Ordering::SeqCst);
    }));

    let _srgb_view = gpu
        .output_texture()
        .create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
            ..Default::default()
        });

    assert_all_scenes_and_retonemap(&mut gpu, &[8])?;
    assert!(!had_error.load(Ordering::SeqCst));
    Ok(())
}

#[test]
fn wgpu_matches_cpu_radiance_with_nee_and_mis() -> anyhow::Result<()> {
    let mut gpu = WgpuPathTracer::new_headless(128, 72)?;
    assert_cpu_gpu_radiance_parity(&mut gpu, &["materials_lighting", "glass_showcase"], 32, 3.0)
}

#[cfg(target_os = "macos")]
#[test]
fn metal_renders_all_scenes_both_kernels_and_retonemaps() -> anyhow::Result<()> {
    let mut gpu = MetalPathTracer::new_headless(160, 90)?;
    // Exercises both trace_main (<32) and trace_simd_pool (>=32).
    assert_all_scenes_and_retonemap(&mut gpu, &[4, 32])
}

#[cfg(target_os = "macos")]
#[test]
fn metal_matches_cpu_radiance_across_all_five_pipelines() -> anyhow::Result<()> {
    let mut gpu = MetalPathTracer::new_headless(128, 72)?;
    assert_cpu_gpu_radiance_parity(
        &mut gpu,
        &[
            "materials_lighting",
            "mixed_geometry",
            "glass_showcase",
            "stress_test",
            "model_showcase",
        ],
        48,
        3.5,
    )
}
