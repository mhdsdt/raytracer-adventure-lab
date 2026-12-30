use std::path::Path;

use crate::core::camera::Camera;
use crate::core::tonemapping::ToneMapper;
use crate::gpu::{PathTracerBackend, RenderDispatch};

pub fn save_rgba_png(path: &str, rgba: &[u8], width: u32, height: u32) -> anyhow::Result<()> {
    ensure_parent_dir(path)?;
    image::save_buffer(path, rgba, width, height, image::ColorType::Rgba8)?;
    Ok(())
}

pub fn save_rgb_png(path: &str, rgb: &[u8], width: u32, height: u32) -> anyhow::Result<()> {
    ensure_parent_dir(path)?;
    image::save_buffer(path, rgb, width, height, image::ColorType::Rgb8)?;
    Ok(())
}

pub fn render_gpu_batches<B: PathTracerBackend>(
    gpu: &mut B,
    camera: &Camera,
    num_samples: u32,
    batch_size: u32,
    max_bounces: u32,
    exposure: f32,
    tonemapper: ToneMapper,
) -> u32 {
    let mut done = 0u32;
    while done < num_samples {
        let batch = (num_samples - done).min(batch_size);
        let dispatch =
            RenderDispatch::headless_batch(camera, batch, max_bounces, exposure, tonemapper, false);
        let actual = gpu.render_dispatch(&dispatch);
        if actual == 0 {
            break;
        }
        done += actual;
    }
    gpu.wait_idle();
    done
}

fn ensure_parent_dir(path: &str) -> anyhow::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}
