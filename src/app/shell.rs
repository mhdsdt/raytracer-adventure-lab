use std::time::Instant;

use minifb::{Key, Window, WindowOptions};

use super::cli::LaunchConfig;
use super::overlay::Overlay;
use super::render_session::RenderSession;
use crate::scenes::catalog;

pub fn run(config: LaunchConfig) -> anyhow::Result<()> {
    let scene = catalog::find_scene(&config.scene_id)
        .ok_or_else(|| anyhow::anyhow!("Scene '{}' not found", config.scene_id))?;

    config.print_startup_summary(scene.object_count());

    let mut session = RenderSession::new(
        scene,
        config.initial_quality,
        config.deterministic,
        config.width,
        config.height,
    );

    if let Some(ref path) = config.export_png {
        return run_headless_export(&mut session, config.samples, path);
    }

    if let Some(num_samples) = config.benchmark {
        return run_benchmark(&mut session, num_samples);
    }

    run_windowed(&mut session, &config)
}

fn run_windowed(session: &mut RenderSession, config: &LaunchConfig) -> anyhow::Result<()> {
    let mut window = Window::new(
        &format!("Ray Tracer — {}", session.scene.name),
        config.width as usize,
        config.height as usize,
        WindowOptions {
            resize: false,
            ..WindowOptions::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("Failed to create window: {}", e))?;

    window.set_target_fps(60);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        handle_input(&window, session);

        let sample_start = Instant::now();
        session.render_step();
        let sample_ms = sample_start.elapsed().as_secs_f32() * 1000.0;

        // Render overlay in-place on the display buffer, then present
        Overlay::render(session, sample_ms);

        window
            .update_with_buffer(&session.display.pixels, config.width as usize, config.height as usize)
            .map_err(|e| anyhow::anyhow!("Display error: {}", e))?;
    }

    Ok(())
}

fn run_benchmark(session: &mut RenderSession, num_samples: u32) -> anyhow::Result<()> {
    println!("Benchmark: rendering {} samples...", num_samples);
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
                i + 1, num_samples, sample_ms, sps, elapsed
            );
        }
    }

    let total = start.elapsed().as_secs_f32();
    let sps = num_samples as f32 / total;
    println!("Done: {} samples in {:.2}s = {:.1} spp/s", num_samples, total, sps);

    Ok(())
}

fn run_headless_export(session: &mut RenderSession, num_samples: u32, path: &str) -> anyhow::Result<()> {
    println!("Headless export: rendering {} samples...", num_samples);
    let start = Instant::now();

    for i in 0..num_samples {
        session.render_step();

        if (i + 1) % 10 == 0 || i + 1 == num_samples {
            let elapsed = start.elapsed().as_secs_f32();
            let sps = (i + 1) as f32 / elapsed;
            println!(
                "  Sample {}/{} — {:.1} spp/s ({:.2}s elapsed)",
                i + 1, num_samples, sps, elapsed
            );
        }
    }

    // Ensure parent directories exist
    if let Some(parent) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Write PNG
    let width = session.display.width;
    let height = session.display.pixels.len() as u32 / width;
    let mut rgb_data = Vec::with_capacity((width * height * 3) as usize);
    for &pixel in &session.display.pixels {
        rgb_data.push(((pixel >> 16) & 0xFF) as u8);
        rgb_data.push(((pixel >> 8) & 0xFF) as u8);
        rgb_data.push((pixel & 0xFF) as u8);
    }

    image::save_buffer(
        path,
        &rgb_data,
        width,
        height,
        image::ColorType::Rgb8,
    )?;

    let total = start.elapsed().as_secs_f32();
    println!("Exported to '{}' ({:.2}s total)", path, total);

    Ok(())
}

fn handle_input(window: &Window, session: &mut RenderSession) {
    if window.is_key_pressed(Key::Q, minifb::KeyRepeat::No) {
        session.cycle_quality();
    }
    if window.is_key_pressed(Key::C, minifb::KeyRepeat::No) {
        session.cycle_camera();
    }
    if window.is_key_pressed(Key::D, minifb::KeyRepeat::No) {
        session.cycle_dof();
    }
}
