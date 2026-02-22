use std::f32::consts::PI;
use std::path::Path;

use super::math::{Color, Vec3};

pub struct EnvironmentMap {
    width: u32,
    height: u32,
    pixels: Vec<Color>,
}

impl EnvironmentMap {
    pub fn load<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        let img = image::open(path)?.into_rgb32f();
        let width = img.width();
        let height = img.height();
        let pixels: Vec<Color> = img
            .pixels()
            .map(|p| Color::rgb(p.0[0], p.0[1], p.0[2]))
            .collect();

        Ok(EnvironmentMap {
            width,
            height,
            pixels,
        })
    }

    /// Equirectangular projection: direction -> texel lookup.
    pub fn sample(&self, direction: Vec3) -> Color {
        let dir = direction.normalized();

        let theta = dir.y.acos();
        let phi = dir.z.atan2(dir.x);

        let u = (phi + PI) / (2.0 * PI);
        let v = theta / PI;

        let x = ((u * self.width as f32) as u32).min(self.width - 1);
        let y = ((v * self.height as f32) as u32).min(self.height - 1);

        let idx = (y * self.width + x) as usize;
        self.pixels[idx]
    }
}
