use clap::Parser;

use raytracer_adventure_lab::app::cli::{CliArgs, LaunchConfig};
use raytracer_adventure_lab::app::shell;

fn main() -> anyhow::Result<()> {
    let args = CliArgs::parse();
    let config = LaunchConfig::from_args(args)?;
    shell::run(config)
}
