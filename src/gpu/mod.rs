#[cfg(target_os = "macos")]
pub mod metal;
pub mod wgpu;

use eframe::egui;

use crate::core::camera::Camera;
use crate::core::math::Color;
use crate::core::scene::Scene;
use crate::core::texture::Texture;
use crate::core::tonemapping::ToneMapper;

#[cfg(target_os = "macos")]
pub use metal::MetalPathTracer;
pub use wgpu::WgpuPathTracer;

#[cfg(target_os = "macos")]
pub type GpuPathTracer = MetalPathTracer;

#[cfg(not(target_os = "macos"))]
pub type GpuPathTracer = WgpuPathTracer;

pub const MAX_SAMPLES: u32 = 4096;

pub(crate) const MAT_DIFFUSE: u32 = 0;
pub(crate) const MAT_SPECULAR: u32 = 1;
pub(crate) const MAT_GLOSSY: u32 = 2;
pub(crate) const MAT_EMISSIVE: u32 = 3;
pub(crate) const MAT_DIELECTRIC: u32 = 4;

pub(crate) const TEX_SOLID: u32 = 0;
pub(crate) const TEX_CHECKER: u32 = 1;

#[derive(Debug, Clone, Copy)]
pub struct RenderDispatch<'a> {
    pub camera: &'a Camera,
    pub samples: u32,
    pub max_bounces: u32,
    pub exposure: f32,
    pub tonemapper: ToneMapper,
    pub update_display: bool,
    pub sync: bool,
}

impl<'a> RenderDispatch<'a> {
    pub fn interactive(
        camera: &'a Camera,
        samples: u32,
        max_bounces: u32,
        exposure: f32,
        tonemapper: ToneMapper,
    ) -> Self {
        RenderDispatch {
            camera,
            samples,
            max_bounces,
            exposure,
            tonemapper,
            update_display: true,
            sync: true,
        }
    }

    pub fn headless_batch(
        camera: &'a Camera,
        samples: u32,
        max_bounces: u32,
        exposure: f32,
        tonemapper: ToneMapper,
        sync: bool,
    ) -> Self {
        RenderDispatch {
            camera,
            samples,
            max_bounces,
            exposure,
            tonemapper,
            update_display: false,
            sync,
        }
    }
}

pub trait PathTracerBackend {
    fn backend_name(&self) -> &str;
    fn upload_scene(&mut self, scene: &Scene) -> anyhow::Result<()>;
    fn render_dispatch(&mut self, params: &RenderDispatch<'_>) -> u32;
    fn retonemap(&self, exposure: f32, tonemapper: ToneMapper);
    fn reset(&mut self);
    fn wait_idle(&mut self);
    fn readback_rgba(&mut self) -> anyhow::Result<Vec<u8>>;
    fn set_env_rotation(&mut self, radians: f32);
    fn sample_count(&self) -> u32;
    fn texture_id(&self) -> Option<egui::TextureId>;
    fn width(&self) -> u32;
    fn height(&self) -> u32;

    fn render_samples(
        &mut self,
        camera: &Camera,
        samples: u32,
        max_bounces: u32,
        exposure: f32,
        tonemapper: ToneMapper,
    ) -> u32 {
        self.render_dispatch(&RenderDispatch::interactive(
            camera,
            samples,
            max_bounces,
            exposure,
            tonemapper,
        ))
    }
}

pub(crate) fn pack_texture(texture: &Texture) -> (Color, u32, f32, Color) {
    match texture {
        Texture::Solid { color } => (*color, TEX_SOLID, 0.0, Color::BLACK),
        Texture::Checker {
            color_a,
            color_b,
            scale,
        } => (*color_a, TEX_CHECKER, *scale, *color_b),
    }
}

pub(crate) fn f32_to_f16(value: f32) -> u16 {
    if !value.is_finite() {
        if value.is_nan() {
            return 0;
        }
        let sign = if value.is_sign_negative() { 0x8000 } else { 0 };
        return sign | 0x7BFF;
    }

    let bits = value.to_bits();
    let sign = (bits >> 16) & 0x8000;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mantissa = bits & 0x7F_FFFF;

    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return (sign | 0x7BFF) as u16;
    }
    if new_exp <= 0 {
        return sign as u16;
    }

    (sign | ((new_exp as u32) << 10) | (mantissa >> 13)) as u16
}

#[cfg(test)]
pub(crate) fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1F) as i32;
    let mant = (bits & 0x03FF) as u32;
    if exp == 0 {
        if mant == 0 {
            f32::from_bits(sign)
        } else {
            let val = (mant as f32) * (2.0_f32).powi(-24);
            if sign != 0 {
                -val
            } else {
                val
            }
        }
    } else if exp == 31 {
        f32::from_bits(sign | 0x7F80_0000 | (mant << 13))
    } else {
        let f_exp = ((exp + 127 - 15) as u32) << 23;
        f32::from_bits(sign | f_exp | (mant << 13))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_to_f16_handles_special_values_and_roundtrip() {
        assert_eq!(f32_to_f16(0.0), 0x0000);
        assert_eq!(f32_to_f16(1.0), 0x3C00);
        assert_eq!(f32_to_f16(f32::NAN), 0x0000);
        assert_eq!(f32_to_f16(f32::INFINITY), 0x7BFF);
        assert_eq!(f32_to_f16(100_000.0), 0x7BFF);
        assert_eq!(f32_to_f16(f32::NEG_INFINITY), 0xFBFF);

        for v in [0.25_f32, 0.5, 1.5, 42.0, -3.5] {
            let back = f16_to_f32(f32_to_f16(v));
            assert!((back - v).abs() < 1e-2);
        }
    }
}
