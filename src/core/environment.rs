use std::f32::consts::PI;
use std::path::Path;

use rand::Rng;

use super::math::{Color, Vec3};
use super::sampling;

const MAX_ALIAS_WIDTH: u32 = 256;
const MAX_ALIAS_HEIGHT: u32 = 128;

#[derive(Debug, Clone, Copy)]
pub struct EnvAliasEntry {
    pub accept_prob: f32,
    pub alias: u32,
    pub pmf: f32,
}

pub struct EnvironmentMap {
    width: u32,
    height: u32,
    pixels: Vec<Color>,
    alias_width: u32,
    alias_height: u32,
    alias_table: Vec<EnvAliasEntry>,
}

impl EnvironmentMap {
    pub fn load<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        let img = image::open(path)?.into_rgb32f();
        let width = img.width();
        let height = img.height();
        let pixels: Vec<Color> = img
            .pixels()
            .map(|p| {
                let clean = |v: f32| if v.is_finite() && v > 0.0 { v } else { 0.0 };
                Color::rgb(clean(p.0[0]), clean(p.0[1]), clean(p.0[2]))
            })
            .collect();

        let alias_width = width.min(MAX_ALIAS_WIDTH);
        let alias_height = height.min(MAX_ALIAS_HEIGHT);
        let alias_table = build_alias_table(width, height, &pixels, alias_width, alias_height);

        Ok(EnvironmentMap {
            width,
            height,
            pixels,
            alias_width,
            alias_height,
            alias_table,
        })
    }

    pub fn as_raw_data(&self) -> (u32, u32, &[Color]) {
        (self.width, self.height, &self.pixels)
    }

    pub fn alias_dims(&self) -> (u32, u32) {
        (self.alias_width, self.alias_height)
    }

    pub fn alias_table(&self) -> &[EnvAliasEntry] {
        &self.alias_table
    }

    pub fn sample(&self, direction: Vec3, rotation_rad: f32) -> Color {
        let dir = direction.normalized();
        let theta = dir.y.clamp(-1.0, 1.0).acos();
        let phi = dir.z.atan2(dir.x) + rotation_rad;

        let u = (phi + PI) / (2.0 * PI);
        let v = theta / PI;
        self.sample_uv(u, v)
    }

    pub fn sample_uv(&self, u: f32, v: f32) -> Color {
        let w = self.width as usize;
        let h = self.height as usize;

        let fx = u.rem_euclid(1.0) * w as f32 - 0.5;
        let fy = v.clamp(0.0, 1.0) * h as f32 - 0.5;

        let x0 = fx.floor() as isize;
        let y0 = fy.floor() as isize;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let ix0 = x0.rem_euclid(w as isize) as usize;
        let ix1 = (x0 + 1).rem_euclid(w as isize) as usize;
        let iy0 = y0.clamp(0, (h - 1) as isize) as usize;
        let iy1 = (y0 + 1).clamp(0, (h - 1) as isize) as usize;

        let c00 = self.pixels[iy0 * w + ix0];
        let c10 = self.pixels[iy0 * w + ix1];
        let c01 = self.pixels[iy1 * w + ix0];
        let c11 = self.pixels[iy1 * w + ix1];

        let top = c00 * (1.0 - tx) + c10 * tx;
        let bot = c01 * (1.0 - tx) + c11 * tx;
        top * (1.0 - ty) + bot * ty
    }

    pub fn sample_importance<R: Rng>(&self, rotation_rad: f32, rng: &mut R) -> (Vec3, Color, f32) {
        let n = self.alias_table.len();
        let col = ((rng.gen::<f32>() * n as f32) as usize).min(n - 1);
        let entry = self.alias_table[col];
        let idx = if rng.gen::<f32>() < entry.accept_prob {
            col
        } else {
            entry.alias as usize
        };

        let aw = self.alias_width as usize;
        let ah = self.alias_height as usize;
        let x = idx % aw;
        let y = idx / aw;

        let u = (x as f32 + rng.gen::<f32>()) / aw as f32;
        let v = (y as f32 + rng.gen::<f32>()) / ah as f32;

        let theta = v * PI;
        let phi_world = u * 2.0 * PI - PI - rotation_rad;
        let sin_theta = theta.sin();
        let dir = Vec3::new(
            sin_theta * phi_world.cos(),
            theta.cos(),
            sin_theta * phi_world.sin(),
        );

        let pmf = self.alias_table[idx].pmf;
        let pdf = pmf * (n as f32) / (2.0 * PI * PI * sin_theta.max(1e-6));
        let radiance = self.sample_uv(u, v);

        (dir, radiance, pdf)
    }

    pub fn pdf(&self, direction: Vec3, rotation_rad: f32) -> f32 {
        let dir = direction.normalized();
        let theta = dir.y.clamp(-1.0, 1.0).acos();
        let phi = dir.z.atan2(dir.x) + rotation_rad;

        let u = ((phi + PI) / (2.0 * PI)).rem_euclid(1.0);
        let v = (theta / PI).clamp(0.0, 1.0);

        let aw = self.alias_width as usize;
        let ah = self.alias_height as usize;
        let x = ((u * aw as f32) as usize).min(aw - 1);
        let y = ((v * ah as f32) as usize).min(ah - 1);
        let idx = y * aw + x;

        let sin_theta = theta.sin().max(1e-6);
        let pmf = self.alias_table[idx].pmf;
        pmf * ((aw * ah) as f32) / (2.0 * PI * PI * sin_theta)
    }
}

fn build_alias_table(
    width: u32,
    height: u32,
    pixels: &[Color],
    alias_w: u32,
    alias_h: u32,
) -> Vec<EnvAliasEntry> {
    let n = (alias_w * alias_h) as usize;
    let mut weights = vec![0.0_f64; n];

    for y in 0..height as usize {
        let theta = (y as f64 + 0.5) * std::f64::consts::PI / height as f64;
        let sin_theta = theta.sin().max(1e-6);
        let ay = (y * alias_h as usize) / height as usize;
        let row = y * width as usize;
        let a_row = ay * alias_w as usize;
        for x in 0..width as usize {
            let ax = (x * alias_w as usize) / width as usize;
            let c = pixels[row + x];
            let lum = (0.2126 * c.r() as f64 + 0.7152 * c.g() as f64 + 0.0722 * c.b() as f64)
                .clamp(1e-4, 65504.0);
            weights[a_row + ax] += lum * sin_theta;
        }
    }

    sampling::build_vose_alias(&weights)
        .into_iter()
        .map(|e| EnvAliasEntry {
            accept_prob: e.accept_prob as f32,
            alias: e.alias as u32,
            pmf: e.pmf as f32,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_alias_table_is_normalized() {
        let env =
            EnvironmentMap::load("assets/env_maps/kloofendal_48d_partly_cloudy_puresky_1k.hdr")
                .expect("bundled HDR asset should load");
        let table = env.alias_table();
        let n = table.len();
        assert!(n > 0);
        assert_eq!(env.alias_dims().0 as usize * env.alias_dims().1 as usize, n);

        let mut pmf_sum = 0.0_f64;
        for entry in table {
            assert!((0.0..=1.0).contains(&entry.accept_prob));
            assert!((entry.alias as usize) < n);
            assert!(entry.pmf > 0.0 && entry.pmf.is_finite());
            pmf_sum += entry.pmf as f64;
        }
        assert!(
            (pmf_sum - 1.0).abs() < 1e-3,
            "Alias table PMF sum should be 1.0, got {}",
            pmf_sum
        );
    }
}
