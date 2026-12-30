use clap::Parser;

use crate::core::tonemapping::ToneMapper;
use crate::presets::QualityPreset;
use crate::scenes;

#[derive(Parser, Debug)]
#[command(name = "raytracer-adventure-lab")]
#[command(about = "Progressive GPU/CPU path tracer with interactive GUI")]
pub struct CliArgs {
    /// Scene to render (default: materials_lighting)
    #[arg(short, long, default_value = "materials_lighting")]
    pub scene: String,

    /// Enable deterministic mode for repeatable results (CPU path)
    #[arg(short, long, default_value_t = false)]
    pub deterministic: bool,

    /// Initial quality profile: draft, preview, quality
    #[arg(short, long, default_value = "preview")]
    pub quality: String,

    /// Tonemapper: aces (default) or reinhard
    #[arg(long, default_value = "aces")]
    pub tonemapper: String,

    /// Use development resolution (960x540) instead of 1280x720
    #[arg(long, default_value_t = false)]
    pub dev_resolution: bool,

    /// Force CPU renderer for headless --export-png / --benchmark
    #[arg(long, default_value_t = false)]
    pub cpu: bool,

    /// Headless benchmark: render N samples and print timing, then exit
    #[arg(long)]
    pub benchmark: Option<u32>,

    /// Export render to PNG (headless, no window)
    #[arg(long)]
    pub export_png: Option<String>,

    /// Number of samples for headless export (default: 64)
    #[arg(long, default_value_t = 64)]
    pub samples: u32,
}

pub struct LaunchConfig {
    pub scene_id: String,
    pub deterministic: bool,
    pub initial_quality: QualityPreset,
    pub tonemapper: ToneMapper,
    pub width: u32,
    pub height: u32,
    pub use_cpu: bool,
    pub benchmark: Option<u32>,
    pub export_png: Option<String>,
    pub samples: u32,
}

impl LaunchConfig {
    pub fn from_args(args: CliArgs) -> anyhow::Result<Self> {
        let scene_ids = scenes::scene_ids();
        if !scene_ids.contains(&args.scene.as_str()) {
            anyhow::bail!(
                "Unknown scene '{}'. Available scenes: {}",
                args.scene,
                scene_ids.join(", ")
            );
        }

        let initial_quality = match args.quality.to_lowercase().as_str() {
            "draft" => QualityPreset::Draft,
            "preview" => QualityPreset::Preview,
            "quality" => QualityPreset::Quality,
            other => anyhow::bail!(
                "Unknown quality '{}'. Options: draft, preview, quality",
                other
            ),
        };

        let tonemapper = match args.tonemapper.to_lowercase().as_str() {
            "aces" | "aces_filmic" => ToneMapper::AcesFilmic,
            "reinhard" => ToneMapper::Reinhard,
            other => anyhow::bail!("Unknown tonemapper '{}'. Options: aces, reinhard", other),
        };

        let (width, height) = if args.dev_resolution {
            (960, 540)
        } else {
            (1280, 720)
        };

        Ok(LaunchConfig {
            scene_id: args.scene,
            deterministic: args.deterministic,
            initial_quality,
            tonemapper,
            width,
            height,
            use_cpu: args.cpu,
            benchmark: args.benchmark,
            export_png: args.export_png,
            samples: args.samples,
        })
    }

    pub fn print_startup_summary(&self, object_count: usize, backend_label: &str) {
        println!("=== Ray Tracer ===");
        println!("Backend:       {}", backend_label);
        println!("Scene:         {}", self.scene_id);
        println!("Objects:       {}", object_count);
        println!("Resolution:    {}x{}", self.width, self.height);
        println!("Quality:       {}", self.initial_quality.name());
        println!("Tonemapper:    {}", self.tonemapper.name());
        println!(
            "Deterministic: {}",
            if self.deterministic || !self.use_cpu {
                "ON"
            } else {
                "OFF"
            }
        );
        if let Some(ref path) = self.export_png {
            println!("Export:        {} ({} samples)", path, self.samples);
        }
        println!("==================");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_args() -> CliArgs {
        CliArgs {
            scene: "materials_lighting".to_string(),
            deterministic: false,
            quality: "preview".to_string(),
            tonemapper: "aces".to_string(),
            dev_resolution: false,
            cpu: false,
            benchmark: None,
            export_png: None,
            samples: 64,
        }
    }

    #[test]
    fn from_args_validates_and_resolves_options() {
        let mut args = base_args();
        args.dev_resolution = true;
        args.quality = "quality".to_string();
        args.tonemapper = "reinhard".to_string();

        let cfg = LaunchConfig::from_args(args).unwrap();
        assert_eq!((cfg.width, cfg.height), (960, 540));
        assert_eq!(cfg.initial_quality, QualityPreset::Quality);
        assert_eq!(cfg.tonemapper, ToneMapper::Reinhard);
    }

    #[test]
    fn from_args_rejects_unknown_scene_quality_and_tonemapper() {
        let mut bad_scene = base_args();
        bad_scene.scene = "nonexistent".to_string();
        assert!(LaunchConfig::from_args(bad_scene).is_err());

        let mut bad_quality = base_args();
        bad_quality.quality = "ultra".to_string();
        assert!(LaunchConfig::from_args(bad_quality).is_err());

        let mut bad_tm = base_args();
        bad_tm.tonemapper = "linear".to_string();
        assert!(LaunchConfig::from_args(bad_tm).is_err());
    }
}
