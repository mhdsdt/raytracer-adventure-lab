use super::math::{Ray, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb {
        min: Vec3 {
            x: f32::INFINITY,
            y: f32::INFINITY,
            z: f32::INFINITY,
        },
        max: Vec3 {
            x: f32::NEG_INFINITY,
            y: f32::NEG_INFINITY,
            z: f32::NEG_INFINITY,
        },
    };

    pub fn new(min: Vec3, max: Vec3) -> Self {
        Aabb { min, max }
    }

    pub fn expand_point(&mut self, p: Vec3) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.min.z = self.min.z.min(p.z);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
        self.max.z = self.max.z.max(p.z);
    }

    pub fn expand(&mut self, other: &Aabb) {
        self.min.x = self.min.x.min(other.min.x);
        self.min.y = self.min.y.min(other.min.y);
        self.min.z = self.min.z.min(other.min.z);
        self.max.x = self.max.x.max(other.max.x);
        self.max.y = self.max.y.max(other.max.y);
        self.max.z = self.max.z.max(other.max.z);
    }

    pub fn from_points(points: &[Vec3]) -> Self {
        let mut bounds = Aabb::EMPTY;
        for &p in points {
            bounds.expand_point(p);
        }
        // Pad degenerate axis-aligned triangles so slab tests never divide by zero.
        let eps = 1e-4;
        if (bounds.max.x - bounds.min.x) < eps {
            bounds.min.x -= eps * 0.5;
            bounds.max.x += eps * 0.5;
        }
        if (bounds.max.y - bounds.min.y) < eps {
            bounds.min.y -= eps * 0.5;
            bounds.max.y += eps * 0.5;
        }
        if (bounds.max.z - bounds.min.z) < eps {
            bounds.min.z -= eps * 0.5;
            bounds.max.z += eps * 0.5;
        }
        bounds
    }

    pub fn merge(a: &Aabb, b: &Aabb) -> Aabb {
        let mut out = *a;
        out.expand(b);
        out
    }

    pub fn centroid(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn surface_area(&self) -> f32 {
        let extent = self.max - self.min;
        2.0 * (extent.x * extent.y + extent.y * extent.z + extent.z * extent.x)
    }

    #[inline]
    pub fn hit_dist(&self, origin: Vec3, inv_dir: Vec3, t_min: f32, t_max: f32) -> Option<f32> {
        let tx0 = (self.min.x - origin.x) * inv_dir.x;
        let tx1 = (self.max.x - origin.x) * inv_dir.x;
        let tmin = t_min.max(tx0.min(tx1));
        let tmax = t_max.min(tx0.max(tx1));

        let ty0 = (self.min.y - origin.y) * inv_dir.y;
        let ty1 = (self.max.y - origin.y) * inv_dir.y;
        let tmin = tmin.max(ty0.min(ty1));
        let tmax = tmax.min(ty0.max(ty1));

        let tz0 = (self.min.z - origin.z) * inv_dir.z;
        let tz1 = (self.max.z - origin.z) * inv_dir.z;
        let tmin = tmin.max(tz0.min(tz1));
        let tmax = tmax.min(tz0.max(tz1));

        if tmax >= tmin {
            Some(tmin)
        } else {
            None
        }
    }

    #[inline]
    pub fn safe_inv_dir(ray: &Ray) -> Vec3 {
        fn inv(d: f32) -> f32 {
            if d.abs() < 1e-12 {
                if d.is_sign_negative() {
                    -1e12
                } else {
                    1e12
                }
            } else {
                1.0 / d
            }
        }
        Vec3::new(
            inv(ray.direction.x),
            inv(ray.direction.y),
            inv(ray.direction.z),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_points_pads_flat_triangle_and_computes_area() {
        let bb = Aabb::from_points(&[
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 3.0),
        ]);
        assert!(bb.max.y - bb.min.y >= 1e-4 - 1e-7);

        let unit = Aabb::new(Vec3::ZERO, Vec3::ONE);
        assert!((unit.surface_area() - 6.0).abs() < 1e-6);
        assert_eq!(unit.centroid(), Vec3::new(0.5, 0.5, 0.5));
    }

    #[test]
    fn hit_dist_handles_axis_parallel_and_miss_rays() {
        let box_aabb = Aabb::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));

        let hit_ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        let inv = Aabb::safe_inv_dir(&hit_ray);
        let t = box_aabb
            .hit_dist(hit_ray.origin, inv, 0.001, 100.0)
            .unwrap();
        assert!((t - 4.0).abs() < 1e-5);

        let miss_ray = Ray::new(Vec3::new(2.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        let inv_miss = Aabb::safe_inv_dir(&miss_ray);
        assert!(box_aabb
            .hit_dist(miss_ray.origin, inv_miss, 0.001, 100.0)
            .is_none());

        assert!(box_aabb.hit_dist(hit_ray.origin, inv, 0.001, 3.5).is_none());
    }
}
