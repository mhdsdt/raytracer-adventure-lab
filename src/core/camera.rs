use rand::Rng;

use super::math::{Ray, Vec3};
use super::scene::CameraPreset;

#[derive(Debug, Clone)]
pub struct Camera {
    pub position: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub fov_radians: f32,
    pub aspect_ratio: f32,
    pub focus_distance: f32,
    pub aperture_radius: f32,
}

impl Camera {
    pub fn look_at(
        position: Vec3,
        target: Vec3,
        vfov_degrees: f32,
        aspect_ratio: f32,
        focus_distance: f32,
        aperture_radius: f32,
    ) -> Self {
        let forward = (target - position).normalized();
        let right = forward.cross(Vec3::UP).normalized();
        let up = right.cross(forward).normalized();

        Camera {
            position,
            forward,
            right,
            up,
            fov_radians: vfov_degrees.to_radians(),
            aspect_ratio,
            focus_distance,
            aperture_radius,
        }
    }

    pub fn get_ray<R: Rng>(
        &self,
        pixel: [u32; 2],
        image_size: [u32; 2],
        jitter: [f32; 2],
        rng: &mut R,
    ) -> Ray {
        let half_height = (self.fov_radians * 0.5).tan();
        let half_width = half_height * self.aspect_ratio;

        let u = (2.0 * (pixel[0] as f32 + jitter[0]) / image_size[0] as f32 - 1.0) * half_width;
        let v = (1.0 - 2.0 * (pixel[1] as f32 + jitter[1]) / image_size[1] as f32) * half_height;

        let ray_dir = (self.forward + self.right * u + self.up * v).normalized();

        if self.aperture_radius <= 0.0 {
            Ray::new(self.position, ray_dir)
        } else {
            let focus_point =
                self.position + ray_dir * (self.focus_distance / ray_dir.dot(self.forward));
            let (lens_dx, lens_dy) = random_in_disk(rng);
            let lens_offset = self.right * (lens_dx * self.aperture_radius)
                + self.up * (lens_dy * self.aperture_radius);
            let new_origin = self.position + lens_offset;
            Ray::new(new_origin, (focus_point - new_origin).normalized())
        }
    }
}

#[derive(Debug, Clone)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub vfov_degrees: f32,
    pub focus_distance: f32,
}

impl OrbitCamera {
    pub fn from_preset(preset: &CameraPreset) -> Self {
        let offset = preset.position - preset.target;
        let distance = offset.length().max(0.1);
        let dir = offset / distance;
        let pitch = dir.y.clamp(-0.999, 0.999).asin();
        let yaw = dir.x.atan2(dir.z);
        OrbitCamera {
            target: preset.target,
            yaw,
            pitch,
            distance,
            vfov_degrees: preset.vfov_degrees,
            focus_distance: preset.focus_distance,
        }
    }

    pub fn position(&self) -> Vec3 {
        let cos_p = self.pitch.cos();
        let offset = Vec3::new(
            self.yaw.sin() * cos_p,
            self.pitch.sin(),
            self.yaw.cos() * cos_p,
        ) * self.distance;
        self.target + offset
    }

    pub fn to_camera(&self, aspect: f32, aperture_radius: f32) -> Camera {
        Camera::look_at(
            self.position(),
            self.target,
            self.vfov_degrees,
            aspect,
            self.focus_distance,
            aperture_radius,
        )
    }

    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        let sensitivity = 0.006;
        self.yaw -= delta_x * sensitivity;
        self.pitch = (self.pitch + delta_y * sensitivity).clamp(-1.52, 1.52);
    }

    pub fn pan(&mut self, delta_x: f32, delta_y: f32) {
        let cam = self.to_camera(1.0, 0.0);
        let speed = self.distance * 0.0015;
        self.target = self.target - cam.right * (delta_x * speed) + cam.up * (delta_y * speed);
    }

    pub fn zoom(&mut self, scroll_delta: f32) {
        let factor = (-scroll_delta * 0.0015).exp();
        self.distance = (self.distance * factor).clamp(0.5, 100.0);
        self.focus_distance = self.distance;
    }
}

fn random_in_disk<R: Rng>(rng: &mut R) -> (f32, f32) {
    loop {
        let x = rng.gen_range(-1.0..1.0_f32);
        let y = rng.gen_range(-1.0..1.0_f32);
        if x * x + y * y < 1.0 {
            return (x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn camera_basis_is_orthonormal_and_center_ray_matches_forward() {
        let cam = Camera::look_at(
            Vec3::new(0.0, 2.0, 5.0),
            Vec3::new(0.0, 0.0, 0.0),
            45.0,
            16.0 / 9.0,
            5.0,
            0.0,
        );
        assert!((cam.forward.length() - 1.0).abs() < 1e-6);
        assert!((cam.right.length() - 1.0).abs() < 1e-6);
        assert!((cam.up.length() - 1.0).abs() < 1e-6);
        assert!(cam.forward.dot(cam.right).abs() < 1e-6);
        assert!(cam.forward.dot(cam.up).abs() < 1e-6);

        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let ray = cam.get_ray([50, 50], [100, 100], [0.0, 0.0], &mut rng);
        assert!((ray.direction - cam.forward).length() < 1e-5);
    }

    #[test]
    fn dof_rays_converge_on_focus_plane() {
        let cam = Camera::look_at(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 45.0, 1.0, 6.0, 0.25);
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        for _ in 0..32 {
            let ray = cam.get_ray([50, 50], [100, 100], [0.0, 0.0], &mut rng);
            let t = (0.0 - ray.origin.z) / ray.direction.z;
            let focus_hit = ray.at(t);
            assert!(
                focus_hit.length() < 1e-4,
                "expected convergence at origin, got {:?}",
                focus_hit
            );
        }
    }

    #[test]
    fn orbit_camera_roundtrips_preset_position_and_clamps_pitch() {
        let preset = CameraPreset {
            name: "Test",
            position: Vec3::new(3.0, 2.0, 4.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            vfov_degrees: 50.0,
            focus_distance: 5.0,
        };
        let mut orbit = OrbitCamera::from_preset(&preset);
        assert!((orbit.position() - preset.position).length() < 1e-4);

        orbit.orbit(0.0, 10_000.0);
        assert!(orbit.pitch <= 1.52 + 1e-6);
        orbit.orbit(0.0, -20_000.0);
        assert!(orbit.pitch >= -1.52 - 1e-6);
    }
}
