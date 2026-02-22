use super::math::{Color, Vec3};

/// Procedural or constant texture evaluated at a world-space point.
#[derive(Debug, Clone)]
pub enum Texture {
    Solid { color: Color },
    Checker {
        color_a: Color,
        color_b: Color,
        scale: f32,
    },
}

impl Texture {
    pub fn solid(color: Color) -> Self {
        Texture::Solid { color }
    }

    pub fn checker(color_a: Color, color_b: Color, scale: f32) -> Self {
        Texture::Checker {
            color_a,
            color_b,
            scale,
        }
    }

    /// Evaluate the texture at a world-space hit point.
    pub fn evaluate(&self, point: Vec3) -> Color {
        match self {
            Texture::Solid { color } => *color,
            Texture::Checker {
                color_a,
                color_b,
                scale,
            } => {
                let sx = (point.x * scale).floor() as i32;
                let sy = (point.y * scale).floor() as i32;
                let sz = (point.z * scale).floor() as i32;
                if (sx + sy + sz) % 2 == 0 {
                    *color_a
                } else {
                    *color_b
                }
            }
        }
    }
}
