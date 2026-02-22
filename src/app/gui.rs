use std::time::Instant;

use eframe::egui;

use super::render_session::RenderSession;
use crate::presets::dof_presets::DofPreset;
use crate::presets::quality_profiles::QualityPreset;
use crate::scenes::catalog;

struct SceneEntry {
    id: &'static str,
    name: &'static str,
}

pub struct RayTracerApp {
    session: RenderSession,
    scene_entries: Vec<SceneEntry>,
    scene_index: usize,
    texture: Option<egui::TextureHandle>,
    last_sample_ms: f32,
    width: u32,
    height: u32,
}

impl RayTracerApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        session: RenderSession,
        scene_entries: Vec<SceneEntry>,
        scene_index: usize,
        width: u32,
        height: u32,
    ) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Self {
            session,
            scene_entries,
            scene_index,
            texture: None,
            last_sample_ms: 0.0,
            width,
            height,
        }
    }

    fn switch_scene(&mut self) {
        let id = self.scene_entries[self.scene_index].id;
        if let Some(scene) = catalog::find_scene(id) {
            self.session = RenderSession::new(
                scene,
                self.session.state.quality,
                self.session.deterministic,
                self.width,
                self.height,
            );
        }
    }

    fn upload_texture(&mut self, ctx: &egui::Context) {
        let width = self.session.display.width as usize;
        let height = self.session.display.pixels.len() / width;

        let rgba: Vec<u8> = self
            .session
            .display
            .pixels
            .iter()
            .flat_map(|&pixel| {
                [
                    ((pixel >> 16) & 0xFF) as u8,
                    ((pixel >> 8) & 0xFF) as u8,
                    (pixel & 0xFF) as u8,
                    255u8,
                ]
            })
            .collect();

        let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);

        match &mut self.texture {
            Some(tex) => tex.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture =
                    Some(ctx.load_texture("render", image, egui::TextureOptions::NEAREST));
            }
        }
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        ctx.input(|input| {
            if input.key_pressed(egui::Key::S) {
                self.scene_index = (self.scene_index + 1) % self.scene_entries.len();
                self.switch_scene();
            }
            if input.key_pressed(egui::Key::Q) {
                self.session.cycle_quality();
            }
            if input.key_pressed(egui::Key::C) {
                self.session.cycle_camera();
            }
            if input.key_pressed(egui::Key::D) {
                self.session.cycle_dof();
            }
        });
    }

    fn draw_side_panel(&mut self, ctx: &egui::Context) {
        // Extract values to avoid borrow conflicts in the closure
        let mut scene_index = self.scene_index;
        let scene_names: Vec<&str> = self.scene_entries.iter().map(|e| e.name).collect();

        let camera_names: Vec<&str> = self
            .session
            .scene
            .camera_presets
            .iter()
            .map(|p| p.name)
            .collect();
        let mut camera_index = self.session.state.camera_preset_index;

        let mut quality = self.session.state.quality;
        let mut dof = self.session.state.dof;
        let mut exposure = self.session.scene.exposure;
        let mut deterministic = self.session.deterministic;
        let mut reset = false;

        let object_count = self.session.scene.object_count();
        let sample_count = self.session.sample_count();
        let spp = self.session.samples_per_second();
        let last_ms = self.last_sample_ms;

        egui::SidePanel::right("controls")
            .resizable(false)
            .exact_width(260.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // -- Scene --
                    ui.heading("Scene");
                    egui::ComboBox::from_id_salt("scene")
                        .selected_text(scene_names[scene_index])
                        .width(ui.available_width() - 8.0)
                        .show_ui(ui, |ui| {
                            for (i, name) in scene_names.iter().enumerate() {
                                ui.selectable_value(&mut scene_index, i, *name);
                            }
                        });

                    ui.add_space(12.0);

                    // -- Camera --
                    ui.heading("Camera");
                    egui::ComboBox::from_id_salt("camera")
                        .selected_text(camera_names[camera_index])
                        .width(ui.available_width() - 8.0)
                        .show_ui(ui, |ui| {
                            for (i, name) in camera_names.iter().enumerate() {
                                ui.selectable_value(&mut camera_index, i, *name);
                            }
                        });

                    ui.add_space(12.0);

                    // -- Rendering --
                    ui.heading("Rendering");
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label("Quality:");
                        let qualities = [
                            QualityPreset::Draft,
                            QualityPreset::Preview,
                            QualityPreset::Quality,
                        ];
                        for q in qualities {
                            ui.selectable_value(&mut quality, q, q.name());
                        }
                    });

                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label("DOF:");
                        let dofs = [DofPreset::Off, DofPreset::Subtle, DofPreset::Strong];
                        for d in dofs {
                            ui.selectable_value(&mut dof, d, d.name());
                        }
                    });

                    ui.add_space(4.0);
                    ui.add(
                        egui::Slider::new(&mut exposure, 0.1..=5.0)
                            .text("Exposure")
                            .step_by(0.05),
                    );

                    ui.checkbox(&mut deterministic, "Deterministic");

                    ui.add_space(8.0);
                    if ui
                        .add_sized([ui.available_width(), 28.0], egui::Button::new("Reset Render"))
                        .clicked()
                    {
                        reset = true;
                    }

                    ui.add_space(12.0);
                    ui.separator();

                    // -- Stats --
                    ui.heading("Stats");
                    ui.add_space(4.0);
                    egui::Grid::new("stats_grid").show(ui, |ui| {
                        ui.label("Objects:");
                        ui.label(format!("{}", object_count));
                        ui.end_row();

                        ui.label("Samples:");
                        ui.label(format!("{}", sample_count));
                        ui.end_row();

                        ui.label("Speed:");
                        ui.label(format!("{:.1} spp/s", spp));
                        ui.end_row();

                        ui.label("Per sample:");
                        ui.label(format!("{:.1} ms", last_ms));
                        ui.end_row();
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.weak("S=Scene  Q=Quality  C=Camera  D=DOF");
                });
            });

        // Apply state changes
        if scene_index != self.scene_index {
            self.scene_index = scene_index;
            self.switch_scene();
        }

        self.session.state.camera_preset_index = camera_index;
        self.session.state.quality = quality;
        self.session.state.dof = dof;
        self.session.deterministic = deterministic;

        // Exposure change: re-tonemap without accumulation reset
        if (exposure - self.session.scene.exposure).abs() > f32::EPSILON {
            self.session.scene.exposure = exposure;
            self.session.refresh_display();
        }

        if reset {
            self.session.force_reset();
        }
    }
}

impl eframe::App for RayTracerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Handle keyboard shortcuts
        self.handle_keyboard(ctx);

        // Render one progressive sample
        let sample_start = Instant::now();
        self.session.render_step();
        self.last_sample_ms = sample_start.elapsed().as_secs_f32() * 1000.0;

        // Upload rendered pixels to GPU texture
        self.upload_texture(ctx);

        // Draw side panel (must come before CentralPanel)
        self.draw_side_panel(ctx);

        // Draw viewport with rendered image
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ref texture) = self.texture {
                let available = ui.available_size();
                let tex_aspect = texture.size_vec2().x / texture.size_vec2().y;
                let avail_aspect = available.x / available.y;

                let display_size = if avail_aspect > tex_aspect {
                    egui::vec2(available.y * tex_aspect, available.y)
                } else {
                    egui::vec2(available.x, available.x / tex_aspect)
                };

                // Center the image
                let offset = (available - display_size) / 2.0;
                ui.add_space(offset.y.max(0.0));
                ui.horizontal(|ui| {
                    ui.add_space(offset.x.max(0.0));
                    ui.add(
                        egui::Image::new(egui::load::SizedTexture::from_handle(texture))
                            .fit_to_exact_size(display_size),
                    );
                });
            }
        });

        // Continuous repaint for progressive rendering
        ctx.request_repaint();
    }
}

/// Launch the interactive windowed GUI.
pub fn run_windowed(
    session: RenderSession,
    scene_id: &str,
    width: u32,
    height: u32,
) -> anyhow::Result<()> {
    // Build scene entry list for the dropdown
    let all_scenes = catalog::all_scenes();
    let scene_entries: Vec<SceneEntry> = all_scenes
        .iter()
        .map(|s| SceneEntry {
            id: s.id,
            name: s.name,
        })
        .collect();
    let scene_index = scene_entries
        .iter()
        .position(|e| e.id == scene_id)
        .unwrap_or(0);

    // Drop the temporary scenes (we only needed their metadata)
    drop(all_scenes);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Ray Tracer — {}", session.scene.name))
            .with_inner_size([
                width as f32 + 280.0, // extra space for panel
                height as f32 + 40.0, // small vertical padding
            ]),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "raytracer-adventure-lab",
        options,
        Box::new(move |cc| {
            Ok(Box::new(RayTracerApp::new(
                cc,
                session,
                scene_entries,
                scene_index,
                width,
                height,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{}", e))
}
