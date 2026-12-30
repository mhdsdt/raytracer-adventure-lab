use rayon::prelude::*;

use crate::core::buffer::AccumulationBuffer;
use crate::core::camera::Camera;
use crate::core::renderer::{self, RenderProfile};
use crate::core::scene::Scene;
use crate::core::tonemapping::{self, ToneMapper};
use crate::gpu::MAX_SAMPLES;
use crate::presets::QualityPreset;

pub struct CpuRenderSession {
    scene: Scene,
    camera: Camera,
    profile: RenderProfile,
    accumulation: AccumulationBuffer,
    tonemapper: ToneMapper,
    deterministic: bool,
}

impl CpuRenderSession {
    pub fn new(
        scene: Scene,
        quality: QualityPreset,
        tonemapper: ToneMapper,
        deterministic: bool,
        width: u32,
        height: u32,
    ) -> Self {
        let camera = scene.default_camera(width, height, 0.0);
        CpuRenderSession {
            scene,
            camera,
            profile: quality.to_render_profile(),
            accumulation: AccumulationBuffer::new(width, height),
            tonemapper,
            deterministic,
        }
    }

    pub fn render_step(&mut self) {
        if self.accumulation.sample_count >= MAX_SAMPLES {
            return;
        }
        let sample_index = self.accumulation.sample_count;
        renderer::render_sample_pass(
            &self.scene,
            &self.camera,
            &self.profile,
            &mut self.accumulation,
            sample_index,
            self.deterministic,
        );
    }

    pub fn width(&self) -> u32 {
        self.accumulation.width
    }

    pub fn height(&self) -> u32 {
        self.accumulation.height
    }

    pub fn tonemap_to_rgb(&self) -> Vec<u8> {
        let width = self.accumulation.width as usize;
        let height = self.accumulation.height as usize;
        let mut rgb = vec![0u8; width * height * 3];
        let acc = &self.accumulation;
        let exposure = self.scene.exposure;
        let tonemapper = self.tonemapper;

        rgb.par_chunks_mut(width * 3)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..width {
                    let color = acc.get_averaged_color(x as u32, y as u32);
                    let px = tonemapping::tonemap(color, exposure, tonemapper).to_pixel();
                    row[x * 3] = ((px >> 16) & 0xFF) as u8;
                    row[x * 3 + 1] = ((px >> 8) & 0xFF) as u8;
                    row[x * 3 + 2] = (px & 0xFF) as u8;
                }
            });

        rgb
    }
}
