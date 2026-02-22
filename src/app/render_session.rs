use std::time::Instant;

use rayon::prelude::*;

use crate::core::accumulation::AccumulationBuffer;
use crate::core::camera::Camera;
use crate::core::image_buffer::ImageBuffer;
use crate::core::renderer;
use crate::core::renderer::RenderProfile;
use crate::core::scene::Scene;
use crate::core::tonemapping;
use crate::presets::quality_profiles::QualityPreset;

use super::reset_policy;
use super::runtime_state::RuntimeState;

pub struct RenderSession {
    pub scene: Scene,
    pub state: RuntimeState,
    pub accumulation: AccumulationBuffer,
    pub display: ImageBuffer,
    pub deterministic: bool,
    prev_state: RuntimeState,
    start_time: Instant,
}

impl RenderSession {
    pub fn new(
        scene: Scene,
        initial_quality: QualityPreset,
        deterministic: bool,
        width: u32,
        height: u32,
    ) -> Self {
        let state = RuntimeState::new(initial_quality);

        RenderSession {
            prev_state: state.clone(),
            scene,
            state,
            accumulation: AccumulationBuffer::new(width, height),
            display: ImageBuffer::new(width, height),
            deterministic,
            start_time: Instant::now(),
        }
    }

    fn build_camera(&self) -> Camera {
        let preset = &self.scene.camera_presets[self.state.camera_preset_index];
        let aspect = self.accumulation.width as f32 / self.accumulation.height as f32;
        Camera::look_at(
            preset.position,
            preset.target,
            preset.vfov_degrees,
            aspect,
            preset.focus_distance,
            self.state.dof.aperture_radius(),
        )
    }

    fn build_render_profile(&self) -> RenderProfile {
        self.state.quality.to_render_profile()
    }

    pub fn check_and_reset(&mut self) {
        if reset_policy::needs_reset(&self.prev_state, &self.state) {
            self.accumulation.clear();
            self.start_time = Instant::now();
            self.prev_state = self.state.clone();
        }
    }

    pub fn render_step(&mut self) {
        self.check_and_reset();

        let camera = self.build_camera();
        let profile = self.build_render_profile();
        let sample_index = self.accumulation.sample_count;

        renderer::render_sample_pass(
            &self.scene,
            &camera,
            &profile,
            &mut self.accumulation,
            sample_index,
            self.deterministic,
        );

        self.update_display();
    }

    /// Re-tonemap and refresh the display buffer without clearing accumulation.
    /// Used when exposure changes.
    pub fn refresh_display(&mut self) {
        self.update_display();
    }

    /// Clear accumulation and restart rendering from scratch.
    pub fn force_reset(&mut self) {
        self.accumulation.clear();
        self.start_time = Instant::now();
    }

    fn update_display(&mut self) {
        let width = self.display.width;
        let acc = &self.accumulation;
        let exposure = self.scene.exposure;
        self.display.pixels
            .par_chunks_mut(width as usize)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..width as usize {
                    let color = acc.get_averaged_color(x as u32, y as u32);
                    let tonemapped = tonemapping::tonemap_reinhard(color, exposure);
                    row[x] = tonemapped.to_pixel();
                }
            });
    }

    pub fn sample_count(&self) -> u32 {
        self.accumulation.sample_count
    }

    pub fn samples_per_second(&self) -> f32 {
        let elapsed = self.start_time.elapsed().as_secs_f32();
        if elapsed > 0.0 {
            self.accumulation.sample_count as f32 / elapsed
        } else {
            0.0
        }
    }

    pub fn cycle_quality(&mut self) {
        self.state.quality = self.state.quality.next();
    }

    pub fn cycle_camera(&mut self) {
        self.state.camera_preset_index =
            (self.state.camera_preset_index + 1) % self.scene.camera_presets.len();
    }

    pub fn cycle_dof(&mut self) {
        self.state.dof = self.state.dof.next();
    }
}
