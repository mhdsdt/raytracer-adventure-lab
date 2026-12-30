use super::aabb::Aabb;
use super::math::{Ray, Vec3};

const TRIANGLE_EPSILON: f32 = 1e-7;

#[derive(Debug, Clone, Copy)]
pub struct HitRecord {
    pub point: Vec3,
    pub normal: Vec3,
    pub t: f32,
    pub front_face: bool,
    pub material_index: usize,
    pub object_index: usize,
}

impl HitRecord {
    pub fn with_face_normal(
        t: f32,
        point: Vec3,
        outward_normal: Vec3,
        ray: &Ray,
        material_index: usize,
    ) -> Self {
        let front_face = ray.direction.dot(outward_normal) < 0.0;
        let normal = if front_face {
            outward_normal
        } else {
            -outward_normal
        };
        HitRecord {
            point,
            normal,
            t,
            front_face,
            material_index,
            object_index: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
    pub material_index: usize,
}

impl Sphere {
    pub fn new(center: Vec3, radius: f32, material_index: usize) -> Self {
        Sphere {
            center,
            radius,
            material_index,
        }
    }

    pub fn aabb(&self) -> Aabb {
        let r = Vec3::new(self.radius, self.radius, self.radius);
        Aabb::new(self.center - r, self.center + r)
    }

    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        let oc = ray.origin - self.center;
        let a = ray.direction.length_squared();
        let half_b = oc.dot(ray.direction);
        let c = oc.length_squared() - self.radius * self.radius;
        let discriminant = half_b * half_b - a * c;

        if discriminant < 0.0 {
            return None;
        }

        let sqrtd = discriminant.sqrt();
        let mut root = (-half_b - sqrtd) / a;
        if root < t_min || root > t_max {
            root = (-half_b + sqrtd) / a;
            if root < t_min || root > t_max {
                return None;
            }
        }

        let point = ray.at(root);
        let outward_normal = (point - self.center) / self.radius;
        Some(HitRecord::with_face_normal(
            root,
            point,
            outward_normal,
            ray,
            self.material_index,
        ))
    }
}

#[derive(Debug, Clone)]
pub struct Triangle {
    pub v0: Vec3,
    pub v1: Vec3,
    pub v2: Vec3,
    pub material_index: usize,
    pub normals: Option<[Vec3; 3]>,
}

impl Triangle {
    pub fn new(v0: Vec3, v1: Vec3, v2: Vec3, material_index: usize) -> Self {
        Triangle {
            v0,
            v1,
            v2,
            material_index,
            normals: None,
        }
    }

    pub fn with_normals(
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        n0: Vec3,
        n1: Vec3,
        n2: Vec3,
        material_index: usize,
    ) -> Self {
        Triangle {
            v0,
            v1,
            v2,
            material_index,
            normals: Some([n0, n1, n2]),
        }
    }

    pub fn aabb(&self) -> Aabb {
        Aabb::from_points(&[self.v0, self.v1, self.v2])
    }

    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        let edge1 = self.v1 - self.v0;
        let edge2 = self.v2 - self.v0;
        let h = ray.direction.cross(edge2);
        let a = edge1.dot(h);

        if a.abs() < TRIANGLE_EPSILON {
            return None;
        }

        let f = 1.0 / a;
        let s = ray.origin - self.v0;
        let u = f * s.dot(h);
        if !(0.0..=1.0).contains(&u) {
            return None;
        }

        let q = s.cross(edge1);
        let v = f * ray.direction.dot(q);
        if v < 0.0 || u + v > 1.0 {
            return None;
        }

        let t = f * edge2.dot(q);
        if t < t_min || t > t_max {
            return None;
        }

        let point = ray.at(t);
        let outward_normal = if let Some([n0, n1, n2]) = self.normals {
            let w = 1.0 - u - v;
            (n0 * w + n1 * u + n2 * v).normalized()
        } else {
            edge1.cross(edge2).normalized()
        };

        Some(HitRecord::with_face_normal(
            t,
            point,
            outward_normal,
            ray,
            self.material_index,
        ))
    }
}

#[derive(Debug, Clone)]
pub enum SceneObject {
    Sphere(Sphere),
    Triangle(Triangle),
}

impl SceneObject {
    pub fn material_index(&self) -> usize {
        match self {
            SceneObject::Sphere(s) => s.material_index,
            SceneObject::Triangle(t) => t.material_index,
        }
    }

    pub fn aabb(&self) -> Aabb {
        match self {
            SceneObject::Sphere(s) => s.aabb(),
            SceneObject::Triangle(t) => t.aabb(),
        }
    }

    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        match self {
            SceneObject::Sphere(s) => s.hit(ray, t_min, t_max),
            SceneObject::Triangle(t) => t.hit(ray, t_min, t_max),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sphere_hit_front_back_and_miss() {
        let s = Sphere::new(Vec3::ZERO, 1.0, 2);

        let front = Ray::new(Vec3::new(0.0, 0.0, 3.0), Vec3::new(0.0, 0.0, -1.0));
        let h = s.hit(&front, 0.001, 100.0).unwrap();
        assert!((h.t - 2.0).abs() < 1e-5);
        assert!(h.front_face);
        assert_eq!(h.normal, Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(h.material_index, 2);

        let inside = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0));
        let h_in = s.hit(&inside, 0.001, 100.0).unwrap();
        assert!((h_in.t - 1.0).abs() < 1e-5);
        assert!(!h_in.front_face);
        assert_eq!(h_in.normal, Vec3::new(0.0, 0.0, 1.0));

        let miss = Ray::new(Vec3::new(2.0, 0.0, 3.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(s.hit(&miss, 0.001, 100.0).is_none());
    }

    #[test]
    fn triangle_hit_flat_and_smooth_normals() {
        let tri = Triangle::new(
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
            1,
        );
        let ray = Ray::new(Vec3::new(0.0, 0.5, 2.0), Vec3::new(0.0, 0.0, -1.0));
        let hit = tri.hit(&ray, 0.001, 100.0).unwrap();
        assert!((hit.t - 2.0).abs() < 1e-5);
        assert!(hit.front_face);
        assert_eq!(hit.normal, Vec3::new(0.0, 0.0, 1.0));

        let parallel = Ray::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.0, 0.0));
        assert!(tri.hit(&parallel, 0.001, 100.0).is_none());

        let smooth = Triangle::with_normals(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0).normalized(),
            Vec3::new(0.0, 1.0, 1.0).normalized(),
            0,
        );
        let r = Ray::new(Vec3::new(0.25, 0.25, 1.0), Vec3::new(0.0, 0.0, -1.0));
        let sh = smooth.hit(&r, 0.001, 10.0).unwrap();
        assert!((sh.normal.length() - 1.0).abs() < 1e-5);
        assert!(sh.normal.x > 0.1 && sh.normal.y > 0.1 && sh.normal.z > 0.5);
    }
}
