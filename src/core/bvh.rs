use super::aabb::Aabb;
use super::geometry::{HitRecord, SceneObject};
use super::math::{Ray, Vec3};

const SAH_NUM_BINS: usize = 12;
const MAX_LEAF_SIZE: usize = 2;

pub enum BvhNode {
    Leaf {
        indices: Vec<usize>,
        bounds: Aabb,
    },
    Interior {
        left: Box<BvhNode>,
        right: Box<BvhNode>,
        bounds: Aabb,
    },
}

impl BvhNode {
    pub fn build(objects: &[SceneObject], indices: &mut [usize]) -> Self {
        if indices.is_empty() {
            return BvhNode::Leaf {
                indices: Vec::new(),
                bounds: Aabb::new(Vec3::ZERO, Vec3::ZERO),
            };
        }

        let aabbs: Vec<Aabb> = objects.iter().map(|o| o.aabb()).collect();
        let centroids: Vec<Vec3> = aabbs.iter().map(|b| b.centroid()).collect();
        Self::build_recursive(&aabbs, &centroids, indices)
    }

    fn build_recursive(aabbs: &[Aabb], centroids: &[Vec3], indices: &mut [usize]) -> Self {
        let n = indices.len();
        let combined = indices
            .iter()
            .skip(1)
            .fold(aabbs[indices[0]], |acc, &i| Aabb::merge(&acc, &aabbs[i]));

        if n <= MAX_LEAF_SIZE {
            return BvhNode::Leaf {
                indices: indices.to_vec(),
                bounds: combined,
            };
        }

        let Some((axis, split_coord)) = find_best_sah_split(aabbs, centroids, indices, &combined)
        else {
            return BvhNode::Leaf {
                indices: indices.to_vec(),
                bounds: combined,
            };
        };

        let mut mid = partition_by_centroid(centroids, indices, axis, split_coord);
        if mid == 0 || mid == n {
            indices.select_nth_unstable_by(n / 2, |&a, &b| {
                axis_component(centroids[a], axis).total_cmp(&axis_component(centroids[b], axis))
            });
            mid = n / 2;
        }

        let (left_indices, right_indices) = indices.split_at_mut(mid);
        let left = Box::new(Self::build_recursive(aabbs, centroids, left_indices));
        let right = Box::new(Self::build_recursive(aabbs, centroids, right_indices));

        BvhNode::Interior {
            bounds: combined,
            left,
            right,
        }
    }

    pub fn bounds(&self) -> &Aabb {
        match self {
            BvhNode::Leaf { bounds, .. } | BvhNode::Interior { bounds, .. } => bounds,
        }
    }

    pub fn max_depth(&self) -> usize {
        match self {
            BvhNode::Leaf { .. } => 1,
            BvhNode::Interior { left, right, .. } => 1 + left.max_depth().max(right.max_depth()),
        }
    }

    pub fn hit(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        objects: &[SceneObject],
    ) -> Option<HitRecord> {
        let inv_dir = Aabb::safe_inv_dir(ray);
        self.bounds().hit_dist(ray.origin, inv_dir, t_min, t_max)?;
        self.hit_ordered(ray, inv_dir, t_min, t_max, objects)
    }

    fn hit_ordered(
        &self,
        ray: &Ray,
        inv_dir: Vec3,
        t_min: f32,
        mut t_max: f32,
        objects: &[SceneObject],
    ) -> Option<HitRecord> {
        match self {
            BvhNode::Leaf { indices, .. } => {
                let mut closest: Option<HitRecord> = None;
                for &idx in indices {
                    if let Some(mut hit) = objects[idx].hit(ray, t_min, t_max) {
                        hit.object_index = idx;
                        t_max = hit.t;
                        closest = Some(hit);
                    }
                }
                closest
            }
            BvhNode::Interior { left, right, .. } => {
                let t_left = left.bounds().hit_dist(ray.origin, inv_dir, t_min, t_max);
                let t_right = right.bounds().hit_dist(ray.origin, inv_dir, t_min, t_max);

                match (t_left, t_right) {
                    (Some(tl), Some(tr)) => {
                        let (first, second, t_second) = if tl <= tr {
                            (left, right, tr)
                        } else {
                            (right, left, tl)
                        };
                        let hit1 = first.hit_ordered(ray, inv_dir, t_min, t_max, objects);
                        let new_t_max = hit1.as_ref().map_or(t_max, |h| h.t);
                        if t_second <= new_t_max {
                            second
                                .hit_ordered(ray, inv_dir, t_min, new_t_max, objects)
                                .or(hit1)
                        } else {
                            hit1
                        }
                    }
                    (Some(_), None) => left.hit_ordered(ray, inv_dir, t_min, t_max, objects),
                    (None, Some(_)) => right.hit_ordered(ray, inv_dir, t_min, t_max, objects),
                    (None, None) => None,
                }
            }
        }
    }

    pub fn hit_any(&self, ray: &Ray, t_min: f32, t_max: f32, objects: &[SceneObject]) -> bool {
        let inv_dir = Aabb::safe_inv_dir(ray);
        if self
            .bounds()
            .hit_dist(ray.origin, inv_dir, t_min, t_max)
            .is_none()
        {
            return false;
        }
        self.hit_any_inner(ray, inv_dir, t_min, t_max, objects)
    }

    fn hit_any_inner(
        &self,
        ray: &Ray,
        inv_dir: Vec3,
        t_min: f32,
        t_max: f32,
        objects: &[SceneObject],
    ) -> bool {
        match self {
            BvhNode::Leaf { indices, .. } => indices
                .iter()
                .any(|&idx| objects[idx].hit(ray, t_min, t_max).is_some()),
            BvhNode::Interior { left, right, .. } => {
                (left
                    .bounds()
                    .hit_dist(ray.origin, inv_dir, t_min, t_max)
                    .is_some()
                    && left.hit_any_inner(ray, inv_dir, t_min, t_max, objects))
                    || (right
                        .bounds()
                        .hit_dist(ray.origin, inv_dir, t_min, t_max)
                        .is_some()
                        && right.hit_any_inner(ray, inv_dir, t_min, t_max, objects))
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Bin {
    bounds: Aabb,
    count: usize,
}

impl Bin {
    const EMPTY: Bin = Bin {
        bounds: Aabb::EMPTY,
        count: 0,
    };

    fn add(&mut self, aabb: &Aabb) {
        self.bounds.expand(aabb);
        self.count += 1;
    }
}

fn find_best_sah_split(
    aabbs: &[Aabb],
    centroids: &[Vec3],
    indices: &[usize],
    parent_bounds: &Aabb,
) -> Option<(usize, f32)> {
    let parent_area = parent_bounds.surface_area();
    if parent_area <= 0.0 {
        return None;
    }
    let leaf_cost = indices.len() as f32;

    let mut best_cost = f32::MAX;
    let mut best_split = None;

    for axis in 0..3 {
        let Some((cmin, extent, bins)) = bin_primitives(aabbs, centroids, indices, axis) else {
            continue;
        };
        if let Some((split_idx, cost)) = best_bin_split(&bins) {
            if cost < best_cost {
                best_cost = cost;
                let split_coord = cmin + extent * ((split_idx + 1) as f32 / SAH_NUM_BINS as f32);
                best_split = Some((axis, split_coord));
            }
        }
    }

    if best_cost < f32::MAX && (0.5 + best_cost / parent_area) < leaf_cost {
        best_split
    } else {
        None
    }
}

fn bin_primitives(
    aabbs: &[Aabb],
    centroids: &[Vec3],
    indices: &[usize],
    axis: usize,
) -> Option<(f32, f32, [Bin; SAH_NUM_BINS])> {
    let mut cmin = f32::INFINITY;
    let mut cmax = f32::NEG_INFINITY;
    for &idx in indices {
        let c = axis_component(centroids[idx], axis);
        cmin = cmin.min(c);
        cmax = cmax.max(c);
    }

    let extent = cmax - cmin;
    if extent < 1e-7 {
        return None;
    }

    let inv_extent = SAH_NUM_BINS as f32 / extent;
    let mut bins = [Bin::EMPTY; SAH_NUM_BINS];
    for &idx in indices {
        let c = axis_component(centroids[idx], axis);
        let b = (((c - cmin) * inv_extent) as usize).min(SAH_NUM_BINS - 1);
        bins[b].add(&aabbs[idx]);
    }
    Some((cmin, extent, bins))
}

fn best_bin_split(bins: &[Bin; SAH_NUM_BINS]) -> Option<(usize, f32)> {
    const SPLITS: usize = SAH_NUM_BINS - 1;
    let mut left_cost = [0.0_f32; SPLITS];
    let mut left_count = [0_usize; SPLITS];
    let mut acc_bounds = Aabb::EMPTY;
    let mut acc_count = 0_usize;

    for i in 0..SPLITS {
        if bins[i].count > 0 {
            acc_bounds.expand(&bins[i].bounds);
            acc_count += bins[i].count;
        }
        left_count[i] = acc_count;
        left_cost[i] = if acc_count > 0 {
            acc_bounds.surface_area() * acc_count as f32
        } else {
            0.0
        };
    }

    let mut best_cost = f32::MAX;
    let mut best_idx = None;
    let mut right_bounds = Aabb::EMPTY;
    let mut right_count = 0_usize;

    for i in (0..SPLITS).rev() {
        let bin = &bins[i + 1];
        if bin.count > 0 {
            right_bounds.expand(&bin.bounds);
            right_count += bin.count;
        }
        if left_count[i] == 0 || right_count == 0 {
            continue;
        }
        let cost = left_cost[i] + right_bounds.surface_area() * right_count as f32;
        if cost < best_cost {
            best_cost = cost;
            best_idx = Some(i);
        }
    }

    best_idx.map(|idx| (idx, best_cost))
}

fn partition_by_centroid(
    centroids: &[Vec3],
    indices: &mut [usize],
    axis: usize,
    split_coord: f32,
) -> usize {
    let mut left = 0;
    let mut right = indices.len();
    while left < right {
        if axis_component(centroids[indices[left]], axis) < split_coord {
            left += 1;
        } else {
            right -= 1;
            indices.swap(left, right);
        }
    }
    left
}

#[inline]
fn axis_component(v: Vec3, axis: usize) -> f32 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::geometry::{Sphere, Triangle};

    #[test]
    fn empty_bvh_never_hits() {
        let empty = BvhNode::build(&[], &mut []);
        let ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0));
        assert!(empty.hit(&ray, 0.001, f32::MAX, &[]).is_none());
        assert!(!empty.hit_any(&ray, 0.001, f32::MAX, &[]));
    }

    #[test]
    fn bvh_matches_brute_force_on_mixed_primitives() {
        let mut objects = Vec::new();
        for ix in -2..=2 {
            for iz in -2..=2 {
                objects.push(SceneObject::Sphere(Sphere::new(
                    Vec3::new(ix as f32 * 1.3, 0.4, iz as f32 * 1.3),
                    0.35,
                    0,
                )));
            }
        }
        objects.push(SceneObject::Triangle(Triangle::new(
            Vec3::new(-3.0, 0.0, -3.0),
            Vec3::new(3.0, 0.0, -3.0),
            Vec3::new(0.0, 3.0, -2.0),
            0,
        )));

        let mut indices: Vec<usize> = (0..objects.len()).collect();
        let bvh = BvhNode::build(&objects, &mut indices);

        for iy in 0..10 {
            for ix in 0..10 {
                let dir = Vec3::new(
                    (ix as f32 - 4.5) * 0.15,
                    (iy as f32 - 4.5) * 0.12 - 0.1,
                    -1.0,
                )
                .normalized();
                let ray = Ray::new(Vec3::new(0.0, 2.0, 6.0), dir);

                let bvh_hit = bvh.hit(&ray, 0.001, f32::MAX, &objects);
                let mut brute_t = f32::MAX;
                let mut brute_hit = false;
                for obj in &objects {
                    if let Some(h) = obj.hit(&ray, 0.001, brute_t) {
                        brute_t = h.t;
                        brute_hit = true;
                    }
                }
                assert_eq!(bvh_hit.is_some(), brute_hit);
                assert_eq!(bvh.hit_any(&ray, 0.001, f32::MAX, &objects), brute_hit);
                if let Some(h) = bvh_hit {
                    assert!((h.t - brute_t).abs() < 1e-4);
                }
            }
        }
    }
}
