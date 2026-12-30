use super::math::{Color, Vec3};

#[derive(Debug, Clone)]
pub enum Texture {
    Solid {
        color: Color,
    },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checker_alternates_across_zero_boundary() {
        let a = Color::WHITE;
        let b = Color::BLACK;
        let tex = Texture::checker(a, b, 1.0);
        assert_eq!(tex.evaluate(Vec3::new(0.5, 0.5, 0.5)), a);
        assert_eq!(tex.evaluate(Vec3::new(1.5, 0.5, 0.5)), b);
        assert_eq!(tex.evaluate(Vec3::new(-0.5, 0.5, 0.5)), b);
        assert_eq!(tex.evaluate(Vec3::new(-1.5, 0.5, 0.5)), a);
    }
}
