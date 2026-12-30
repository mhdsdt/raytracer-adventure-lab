use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const ONE: Vec3 = Vec3 {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };
    pub const UP: Vec3 = Vec3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }

    pub fn dot(self, other: Vec3) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Vec3) -> Vec3 {
        Vec3 {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    pub fn normalized(self) -> Vec3 {
        let len = self.length();
        if len > 0.0 {
            self / len
        } else {
            Vec3::ZERO
        }
    }

    pub fn reflect(self, normal: Vec3) -> Vec3 {
        self - normal * 2.0 * self.dot(normal)
    }

    pub fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
        a * (1.0 - t) + b * t
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, rhs: Vec3) -> Vec3 {
        Vec3::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Vec3) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, rhs: Vec3) -> Vec3 {
        Vec3::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, rhs: f32) -> Vec3 {
        Vec3::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl Mul<Vec3> for f32 {
    type Output = Vec3;
    fn mul(self, rhs: Vec3) -> Vec3 {
        rhs * self
    }
}

impl Mul<Vec3> for Vec3 {
    type Output = Vec3;
    fn mul(self, rhs: Vec3) -> Vec3 {
        Vec3::new(self.x * rhs.x, self.y * rhs.y, self.z * rhs.z)
    }
}

impl MulAssign<f32> for Vec3 {
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
        self.z *= rhs;
    }
}

impl Div<f32> for Vec3 {
    type Output = Vec3;
    fn div(self, rhs: f32) -> Vec3 {
        Vec3::new(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

pub type Color = Vec3;

impl Color {
    pub const BLACK: Color = Color {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const WHITE: Color = Color {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };

    pub fn rgb(r: f32, g: f32, b: f32) -> Color {
        Vec3::new(r, g, b)
    }

    pub fn r(self) -> f32 {
        self.x
    }

    pub fn g(self) -> f32 {
        self.y
    }

    pub fn b(self) -> f32 {
        self.z
    }

    pub fn to_pixel(self) -> u32 {
        fn linear_to_srgb(c: f32) -> u8 {
            let c = if c.is_finite() {
                c.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let corrected = if c <= 0.0031308 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (corrected * 255.0 + 0.5) as u8
        }
        let r = linear_to_srgb(self.r());
        let g = linear_to_srgb(self.g());
        let b = linear_to_srgb(self.b());
        (r as u32) << 16 | (g as u32) << 8 | (b as u32)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Ray { origin, direction }
    }

    pub fn at(self, t: f32) -> Vec3 {
        self.origin + self.direction * t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vec3_operations_and_zero_normalize() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(4.0, -5.0, 6.0);
        assert_eq!(a.dot(b), 12.0);

        let c = a.cross(b);
        assert!(c.dot(a).abs() < 1e-5);
        assert!(c.dot(b).abs() < 1e-5);

        assert_eq!(Vec3::ZERO.normalized(), Vec3::ZERO);
        assert!((a.normalized().length() - 1.0).abs() < 1e-6);

        let reflected = Vec3::new(1.0, -1.0, 0.0).reflect(Vec3::UP);
        assert_eq!(reflected, Vec3::new(1.0, 1.0, 0.0));
        assert_eq!(
            Vec3::lerp(Vec3::ZERO, Vec3::ONE, 0.25),
            Vec3::new(0.25, 0.25, 0.25)
        );
    }

    #[test]
    fn color_to_pixel_srgb_and_clamping() {
        assert_eq!(Color::BLACK.to_pixel(), 0x000000);
        assert_eq!(Color::WHITE.to_pixel(), 0xFFFFFF);
        assert_eq!(
            Color::rgb(-1.0, f32::NAN, f32::INFINITY).to_pixel(),
            0x000000
        );

        let low = Color::rgb(0.002, 0.0, 0.0).to_pixel() >> 16;
        let expected_low = (12.92 * 0.002 * 255.0 + 0.5) as u32;
        assert_eq!(low, expected_low);

        let mid = (Color::rgb(0.5, 0.5, 0.5).to_pixel() >> 16) & 0xFF;
        assert!((mid as i32 - 188).abs() <= 1);
    }

    #[test]
    fn ray_at_advances_linearly() {
        let ray = Ray::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(ray.at(2.5), Vec3::new(1.0, 4.5, 3.0));
    }
}
