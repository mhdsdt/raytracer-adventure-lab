use std::time::Instant;

use eframe::egui;

use crate::core::camera::{Camera, OrbitCamera};
use crate::core::scene::Scene;
use crate::core::tonemapping::ToneMapper;
use crate::gpu::{GpuPathTracer, PathTracerBackend, MAX_SAMPLES};
use crate::presets::{DofPreset, QualityPreset};
use crate::scenes;

use super::export;

const MAX_SAMPLES_PER_FRAME: u32 = 256;

pub struct GuiLaunchConfig {
    pub scene_id: String,
    pub initial_quality: QualityPreset,
    pub tonemapper: ToneMapper,
    pub width: u32,
    pub height: u32,
}

struct SceneEntry {
    id: &'static str,
    name: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RenderParams {
    quality: QualityPreset,
    camera_preset_index: usize,
    dof: DofPreset,
}

struct PanelState {
    scene_index: usize,
    camera_index: usize,
    quality: QualityPreset,
    dof: DofPreset,
    tonemapper: ToneMapper,
    exposure: f32,
    env_rotation_deg: f32,
    reset: bool,
    save_png: bool,
}

struct StatsSnapshot {
    object_count: usize,
    sample_count: u32,
    avg_sps: f32,
    avg_ms_per_sample: f32,
    batch: u32,
    backend_name: String,
}

pub struct RayTracerApp {
    gpu: GpuPathTracer,
    scene: Scene,
    scene_entries: Vec<SceneEntry>,
    scene_index: usize,
    params: RenderParams,
    prev_params: RenderParams,
    orbit: OrbitCamera,
    tonemapper: ToneMapper,
    exposure: f32,
    env_rotation_deg: f32,
    samples_per_frame: u32,
    render_start: Instant,
    last_gpu_ms: f32,
    camera_moving: bool,
    status_message: Option<String>,
    width: u32,
    height: u32,
}

impl RayTracerApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        scene: Scene,
        scene_entries: Vec<SceneEntry>,
        scene_index: usize,
        config: GuiLaunchConfig,
    ) -> anyhow::Result<Self> {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("eframe wgpu render state unavailable"))?;

        let mut gpu = GpuPathTracer::new(render_state, config.width, config.height)?;
        let exposure = scene.exposure;
        let env_rotation_deg = scene.env_rotation.to_degrees().rem_euclid(360.0);
        let orbit = OrbitCamera::from_preset(&scene.camera_presets[0]);
        gpu.upload_scene(&scene)?;

        let params = RenderParams {
            quality: config.initial_quality,
            camera_preset_index: 0,
            dof: DofPreset::Off,
        };

        Ok(Self {
            gpu,
            scene,
            scene_entries,
            scene_index,
            params,
            prev_params: params,
            orbit,
            tonemapper: config.tonemapper,
            exposure,
            env_rotation_deg,
            samples_per_frame: 4,
            render_start: Instant::now(),
            last_gpu_ms: 0.0,
            camera_moving: false,
            status_message: None,
            width: config.width,
            height: config.height,
        })
    }

    fn reset_accumulation(&mut self) {
        self.gpu.reset();
        self.render_start = Instant::now();
        self.samples_per_frame = 1;
    }

    fn switch_scene(&mut self, ctx: &egui::Context) {
        let id = self.scene_entries[self.scene_index].id;
        let Some(scene) = scenes::find_scene(id) else {
            return;
        };
        if let Err(e) = self.gpu.upload_scene(&scene) {
            self.status_message = Some(format!("Scene upload failed: {}", e));
            return;
        }
        self.exposure = scene.exposure;
        self.env_rotation_deg = scene.env_rotation.to_degrees().rem_euclid(360.0);
        self.params.camera_preset_index = 0;
        self.prev_params.camera_preset_index = 0;
        self.orbit = OrbitCamera::from_preset(&scene.camera_presets[0]);
        self.render_start = Instant::now();
        self.samples_per_frame = 2;
        self.status_message = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "Ray Tracer — {}",
            scene.name
        )));
        self.scene = scene;
    }

    fn build_camera(&self) -> Camera {
        let aspect = self.width as f32 / self.height as f32;
        self.orbit
            .to_camera(aspect, self.params.dof.aperture_radius())
    }

    fn check_and_reset(&mut self) {
        if self.params.camera_preset_index != self.prev_params.camera_preset_index {
            self.orbit = OrbitCamera::from_preset(
                &self.scene.camera_presets[self.params.camera_preset_index],
            );
            self.prev_params.camera_preset_index = self.params.camera_preset_index;
            self.reset_accumulation();
        }
        if self.params.quality != self.prev_params.quality
            || self.params.dof != self.prev_params.dof
        {
            self.prev_params = self.params;
            self.reset_accumulation();
        }
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        let (next_scene, next_quality, next_camera, next_dof, next_tm, reset_cam, quit) = ctx
            .input(|input| {
                (
                    input.key_pressed(egui::Key::S),
                    input.key_pressed(egui::Key::Q),
                    input.key_pressed(egui::Key::C),
                    input.key_pressed(egui::Key::D),
                    input.key_pressed(egui::Key::T),
                    input.key_pressed(egui::Key::R),
                    input.key_pressed(egui::Key::Escape),
                )
            });

        if quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if next_scene {
            self.scene_index = (self.scene_index + 1) % self.scene_entries.len();
            self.switch_scene(ctx);
        }
        if next_quality {
            self.params.quality = self.params.quality.next();
        }
        if next_camera {
            self.params.camera_preset_index =
                (self.params.camera_preset_index + 1) % self.scene.camera_presets.len();
        }
        if next_dof {
            self.params.dof = self.params.dof.next();
        }
        if next_tm {
            self.tonemapper = self.tonemapper.next();
            self.gpu.retonemap(self.exposure, self.tonemapper);
        }
        if reset_cam {
            self.orbit = OrbitCamera::from_preset(
                &self.scene.camera_presets[self.params.camera_preset_index],
            );
            self.reset_accumulation();
        }
    }

    fn save_screenshot(&mut self) {
        let scene_id = self.scene_entries[self.scene_index].id;
        let samples = self.gpu.sample_count();
        let path = format!("output/{}_{}spp.png", scene_id, samples);
        let result = self.gpu.readback_rgba().and_then(|rgba| {
            export::save_rgba_png(&path, &rgba, self.gpu.width(), self.gpu.height())
        });
        self.status_message = Some(match result {
            Ok(()) => format!("Saved {}", path),
            Err(e) => format!("Save failed: {}", e),
        });
    }

    fn step_gpu_frame(&mut self) {
        if self.gpu.sample_count() >= MAX_SAMPLES {
            return;
        }

        // Target ~10 ms GPU work per frame to keep the UI responsive at 60 fps.
        if self.camera_moving {
            self.samples_per_frame = 2;
        } else if self.gpu.sample_count() > 0 && self.last_gpu_ms > 0.01 {
            if self.last_gpu_ms < 8.0 && self.samples_per_frame < MAX_SAMPLES_PER_FRAME {
                self.samples_per_frame = ((self.samples_per_frame * 3) / 2)
                    .max(self.samples_per_frame + 1)
                    .min(MAX_SAMPLES_PER_FRAME);
            } else if self.last_gpu_ms > 13.0 && self.samples_per_frame > 1 {
                self.samples_per_frame = ((self.samples_per_frame * 3) / 4).max(1);
            }
        }

        let camera = self.build_camera();
        let max_bounces = self.params.quality.to_render_profile().max_bounces;

        let gpu_start = Instant::now();
        self.gpu.render_samples(
            &camera,
            self.samples_per_frame,
            max_bounces,
            self.exposure,
            self.tonemapper,
        );
        self.last_gpu_ms = gpu_start.elapsed().as_secs_f32() * 1000.0;
    }

    fn stats_snapshot(&self) -> StatsSnapshot {
        let sample_count = self.gpu.sample_count();
        let elapsed_secs = self.render_start.elapsed().as_secs_f32().max(0.001);
        StatsSnapshot {
            object_count: self.scene.object_count(),
            sample_count,
            avg_sps: sample_count as f32 / elapsed_secs,
            avg_ms_per_sample: if sample_count > 0 {
                (elapsed_secs * 1000.0) / sample_count as f32
            } else {
                0.0
            },
            batch: self.samples_per_frame,
            backend_name: self.gpu.backend_name().to_string(),
        }
    }

    fn draw_side_panel(&mut self, ctx: &egui::Context) {
        let scene_names: Vec<&str> = self.scene_entries.iter().map(|e| e.name).collect();
        let camera_names: Vec<&str> = self.scene.camera_presets.iter().map(|p| p.name).collect();
        let has_env_map = self.scene.env_map.is_some();
        let stats = self.stats_snapshot();
        let status = self.status_message.clone();

        let mut panel = PanelState {
            scene_index: self.scene_index,
            camera_index: self.params.camera_preset_index,
            quality: self.params.quality,
            dof: self.params.dof,
            tonemapper: self.tonemapper,
            exposure: self.exposure,
            env_rotation_deg: self.env_rotation_deg,
            reset: false,
            save_png: false,
        };

        egui::SidePanel::right("controls")
            .resizable(false)
            .exact_width(270.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    draw_scene_and_camera_controls(ui, &scene_names, &camera_names, &mut panel);
                    draw_render_controls(ui, &mut panel);
                    draw_post_controls(ui, has_env_map, status.as_deref(), &mut panel);
                    draw_stats_section(ui, &stats);
                });
            });

        self.apply_panel_changes(ctx, panel, has_env_map);
    }

    fn apply_panel_changes(&mut self, ctx: &egui::Context, panel: PanelState, has_env_map: bool) {
        let mut scene_changed = false;
        if panel.scene_index != self.scene_index {
            self.scene_index = panel.scene_index;
            self.switch_scene(ctx);
            scene_changed = true;
        }

        if !scene_changed {
            self.params.camera_preset_index = panel.camera_index;
        }
        self.params.quality = panel.quality;
        self.params.dof = panel.dof;

        if !scene_changed
            && ((panel.exposure - self.exposure).abs() > f32::EPSILON
                || panel.tonemapper != self.tonemapper)
        {
            self.exposure = panel.exposure;
            self.tonemapper = panel.tonemapper;
            self.gpu.retonemap(self.exposure, self.tonemapper);
        }

        if !scene_changed
            && has_env_map
            && (panel.env_rotation_deg - self.env_rotation_deg).abs() > 0.01
        {
            self.env_rotation_deg = panel.env_rotation_deg;
            self.gpu
                .set_env_rotation(panel.env_rotation_deg.to_radians());
            self.reset_accumulation();
        }

        if panel.reset {
            self.orbit = OrbitCamera::from_preset(
                &self.scene.camera_presets[self.params.camera_preset_index],
            );
            self.reset_accumulation();
        }
        if panel.save_png {
            self.save_screenshot();
        }

        self.check_and_reset();
    }

    fn draw_viewport(&mut self, ctx: &egui::Context) {
        self.camera_moving = false;
        let Some(tex_id) = self.gpu.texture_id() else {
            return;
        };
        let tex_aspect = self.gpu.width() as f32 / self.gpu.height() as f32;

        egui::CentralPanel::default().show(ctx, |ui| {
            let available = ui.available_size();
            if available.x <= 0.0 || available.y <= 0.0 {
                return;
            }
            let display_size = if available.x / available.y > tex_aspect {
                egui::vec2(available.y * tex_aspect, available.y)
            } else {
                egui::vec2(available.x, available.x / tex_aspect)
            };

            let offset = (available - display_size) / 2.0;
            ui.add_space(offset.y.max(0.0));
            ui.horizontal(|ui| {
                ui.add_space(offset.x.max(0.0));
                let response = ui.add(
                    egui::Image::new(egui::load::SizedTexture::new(tex_id, display_size))
                        .fit_to_exact_size(display_size)
                        .sense(egui::Sense::drag()),
                );

                if response.dragged_by(egui::PointerButton::Primary) {
                    let d = response.drag_delta();
                    if d.x != 0.0 || d.y != 0.0 {
                        self.orbit.orbit(d.x, d.y);
                        self.camera_moving = true;
                        self.reset_accumulation();
                    }
                } else if response.dragged_by(egui::PointerButton::Secondary)
                    || response.dragged_by(egui::PointerButton::Middle)
                {
                    let d = response.drag_delta();
                    if d.x != 0.0 || d.y != 0.0 {
                        self.orbit.pan(d.x, d.y);
                        self.camera_moving = true;
                        self.reset_accumulation();
                    }
                }

                if response.hovered() {
                    let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll_y.abs() > 0.01 {
                        self.orbit.zoom(scroll_y);
                        self.camera_moving = true;
                        self.reset_accumulation();
                    }
                }
            });
        });
    }
}

fn draw_scene_and_camera_controls(
    ui: &mut egui::Ui,
    scene_names: &[&str],
    camera_names: &[&str],
    panel: &mut PanelState,
) {
    ui.heading("Scene");
    egui::ComboBox::from_id_salt("scene")
        .selected_text(scene_names[panel.scene_index])
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            for (i, name) in scene_names.iter().enumerate() {
                ui.selectable_value(&mut panel.scene_index, i, *name);
            }
        });

    ui.add_space(10.0);
    ui.heading("Camera");
    egui::ComboBox::from_id_salt("camera")
        .selected_text(camera_names[panel.camera_index])
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            for (i, name) in camera_names.iter().enumerate() {
                ui.selectable_value(&mut panel.camera_index, i, *name);
            }
        });
    ui.weak("Drag: orbit  Right-drag: pan  Scroll: zoom");
    ui.add_space(10.0);
}

fn draw_render_controls(ui: &mut egui::Ui, panel: &mut PanelState) {
    ui.heading("Rendering");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Quality:");
        for q in [
            QualityPreset::Draft,
            QualityPreset::Preview,
            QualityPreset::Quality,
        ] {
            ui.selectable_value(&mut panel.quality, q, q.name());
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("DOF:");
        for d in [DofPreset::Off, DofPreset::Subtle, DofPreset::Strong] {
            ui.selectable_value(&mut panel.dof, d, d.name());
        }
    });
    ui.add_space(8.0);
}

fn draw_post_controls(
    ui: &mut egui::Ui,
    has_env_map: bool,
    status: Option<&str>,
    panel: &mut PanelState,
) {
    ui.heading("Post-Processing (Live)");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Tonemap:");
        for tm in [ToneMapper::AcesFilmic, ToneMapper::Reinhard] {
            ui.selectable_value(&mut panel.tonemapper, tm, tm.name());
        }
    });
    ui.add_space(4.0);
    ui.add(
        egui::Slider::new(&mut panel.exposure, 0.1..=5.0)
            .text("Exposure")
            .step_by(0.05),
    );
    if has_env_map {
        ui.add_space(4.0);
        ui.add(
            egui::Slider::new(&mut panel.env_rotation_deg, 0.0..=360.0)
                .text("Sky Yaw")
                .suffix("°")
                .step_by(1.0),
        );
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let btn_w = (ui.available_width() - 8.0) * 0.5;
        if ui
            .add_sized([btn_w, 28.0], egui::Button::new("Reset Render"))
            .clicked()
        {
            panel.reset = true;
        }
        if ui
            .add_sized([btn_w, 28.0], egui::Button::new("Save PNG"))
            .clicked()
        {
            panel.save_png = true;
        }
    });

    if let Some(msg) = status {
        ui.add_space(4.0);
        ui.small(msg);
    }
    ui.add_space(10.0);
    ui.separator();
}

fn draw_stats_section(ui: &mut egui::Ui, stats: &StatsSnapshot) {
    ui.heading("Stats");
    ui.add_space(4.0);

    let progress = (stats.sample_count as f32 / MAX_SAMPLES as f32).clamp(0.0, 1.0);
    let bar_text = if stats.sample_count >= MAX_SAMPLES {
        format!("{} spp (Converged)", stats.sample_count)
    } else {
        format!("{} / {} spp", stats.sample_count, MAX_SAMPLES)
    };
    ui.add(egui::ProgressBar::new(progress).text(bar_text));
    ui.add_space(4.0);

    egui::Grid::new("stats_grid").show(ui, |ui| {
        ui.label("Renderer:");
        ui.label(&stats.backend_name);
        ui.end_row();
        ui.label("Objects:");
        ui.label(format!("{}", stats.object_count));
        ui.end_row();
        ui.label("Throughput:");
        ui.label(format!("{:.1} spp/s", stats.avg_sps));
        ui.end_row();
        ui.label("Avg / sample:");
        ui.label(format!("{:.2} ms", stats.avg_ms_per_sample));
        ui.end_row();
        ui.label("Batch:");
        ui.label(format!("{} spp/frame", stats.batch));
        ui.end_row();
    });

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(4.0);
    ui.weak("S=Scene  Q=Quality  C=Camera  D=DOF");
    ui.weak("T=Tonemap  R=Reset Cam  Esc=Quit");
}

impl eframe::App for RayTracerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_keyboard(ctx);
        self.check_and_reset();
        self.step_gpu_frame();
        self.draw_side_panel(ctx);
        self.draw_viewport(ctx);

        if self.gpu.sample_count() < MAX_SAMPLES {
            ctx.request_repaint();
        }
    }
}

pub fn run_windowed(scene: Scene, config: GuiLaunchConfig) -> anyhow::Result<()> {
    let scene_entries: Vec<SceneEntry> = scenes::scene_entries()
        .into_iter()
        .map(|(id, name)| SceneEntry { id, name })
        .collect();
    let scene_index = scene_entries
        .iter()
        .position(|e| e.id == config.scene_id)
        .unwrap_or(0);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Ray Tracer — {}", scene.name))
            .with_inner_size([config.width as f32 + 290.0, config.height as f32 + 40.0]),
        centered: true,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "raytracer-adventure-lab",
        options,
        Box::new(move |cc| {
            let app = RayTracerApp::new(cc, scene, scene_entries, scene_index, config)?;
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{}", e))
}
