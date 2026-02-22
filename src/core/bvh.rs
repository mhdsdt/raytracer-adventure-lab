use super::aabb::Aabb;
use super::geometry::{HitRecord, SceneObject};
use super::math::Ray;

const SAH_NUM_BINS: usize = 12;
const MAX_LEAF_SIZE: usize = 4;

/// A BVH node built with Surface Area Heuristic (SAH).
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
    /// Build a BVH from scene objects using binned SAH.
    pub fn build(objects: &[SceneObject], indices: &mut [usize]) -> Self {
        let n = indices.len();

        let combined = indices.iter().fold(objects[indices[0]].aabb(), |acc, &i| {
            Aabb::merge(&acc, &objects[i].aabb())
        });

        if n <= MAX_LEAF_SIZE {
            return BvhNode::Leaf {
                indices: indices.to_vec(),
                bounds: combined,
            };
        }

        // Try SAH split on each axis
        if let Some((axis, split_pos)) = find_best_sah_split(objects, indices, &combined) {
            // Sort along best axis and split
            indices.sort_unstable_by(|&a, &b| {
                centroid_axis(&objects[a].aabb(), axis)
                    .partial_cmp(&centroid_axis(&objects[b].aabb(), axis))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            let pos = split_pos.max(1).min(n - 1);
            let (left_indices, right_indices) = indices.split_at_mut(pos);

            let left = Box::new(BvhNode::build(objects, left_indices));
            let right = Box::new(BvhNode::build(objects, right_indices));

            BvhNode::Interior {
                bounds: combined,
                left,
                right,
            }
        } else {
            // SAH couldn't find a beneficial split
            BvhNode::Leaf {
                indices: indices.to_vec(),
                bounds: combined,
            }
        }
    }

    pub fn bounds(&self) -> &Aabb {
        match self {
            BvhNode::Leaf { bounds, .. } => bounds,
            BvhNode::Interior { bounds, .. } => bounds,
        }
    }

    /// Traverse the BVH and find the closest intersection.
    pub fn hit(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        objects: &[SceneObject],
    ) -> Option<HitRecord> {
        if !self.bounds().hit(ray, t_min, t_max) {
            return None;
        }

        match self {
            BvhNode::Leaf { indices, .. } => {
                let mut closest: Option<HitRecord> = None;
                let mut closest_t = t_max;
                for &idx in indices {
                    if let Some(hit) = objects[idx].hit(ray, t_min, closest_t) {
                        closest_t = hit.t;
                        closest = Some(hit);
                    }
                }
                closest
            }
            BvhNode::Interior { left, right, .. } => {
                let hit_left = left.hit(ray, t_min, t_max, objects);
                let new_t_max = hit_left.as_ref().map_or(t_max, |h| h.t);
                let hit_right = right.hit(ray, t_min, new_t_max, objects);
                hit_right.or(hit_left)
            }
        }
    }
}

/// Find the best SAH split across all 3 axes.
/// Returns `Some((axis, split_count))` or `None` if leaf is cheaper.
fn find_best_sah_split(
    objects: &[SceneObject],
    indices: &mut [usize],
    parent_bounds: &Aabb,
) -> Option<(usize, usize)> {
    let n = indices.len();
    let parent_area = parent_bounds.surface_area();
    let leaf_cost = n as f32;

    let mut best_cost = f32::MAX;
    let mut best_axis = 0;
    let mut best_split = n / 2;

    for axis in 0..3 {
        // Sort indices along this axis
        indices.sort_unstable_by(|&a, &b| {
            centroid_axis(&objects[a].aabb(), axis)
                .partial_cmp(&centroid_axis(&objects[b].aabb(), axis))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let cmin = centroid_axis(&objects[indices[0]].aabb(), axis);
        let cmax = centroid_axis(&objects[indices[n - 1]].aabb(), axis);

        if (cmax - cmin).abs() < 1e-7 {
            continue;
        }

        // Bin objects
        let inv_extent = SAH_NUM_BINS as f32 / (cmax - cmin);
        let mut bins = [Bin::empty(); SAH_NUM_BINS];

        for &idx in indices.iter() {
            let c = centroid_axis(&objects[idx].aabb(), axis);
            let b = ((c - cmin) * inv_extent) as usize;
            let b = b.min(SAH_NUM_BINS - 1);
            bins[b].count += 1;
            if bins[b].count == 1 {
                bins[b].bounds = objects[idx].aabb();
            } else {
                bins[b].bounds = Aabb::merge(&bins[b].bounds, &objects[idx].aabb());
            }
        }

        // Prefix sweep (left to right)
        let mut left_area = [0.0_f32; SAH_NUM_BINS - 1];
        let mut left_count = [0_usize; SAH_NUM_BINS - 1];
        {
            let mut acc_bounds = bins[0].bounds;
            let mut acc_count = bins[0].count;
            left_area[0] = if acc_count > 0 { acc_bounds.surface_area() } else { 0.0 };
            left_count[0] = acc_count;

            for i in 1..(SAH_NUM_BINS - 1) {
                if bins[i].count > 0 {
                    acc_bounds = if acc_count > 0 {
                        Aabb::merge(&acc_bounds, &bins[i].bounds)
                    } else {
                        bins[i].bounds
                    };
                }
                acc_count += bins[i].count;
                left_area[i] = if acc_count > 0 { acc_bounds.surface_area() } else { 0.0 };
                left_count[i] = acc_count;
            }
        }

        // Suffix sweep (right to left)
        let mut right_area = [0.0_f32; SAH_NUM_BINS - 1];
        let mut right_count = [0_usize; SAH_NUM_BINS - 1];
        {
            let last = SAH_NUM_BINS - 1;
            let mut acc_bounds = bins[last].bounds;
            let mut acc_count = bins[last].count;
            right_area[last - 1] = if acc_count > 0 { acc_bounds.surface_area() } else { 0.0 };
            right_count[last - 1] = acc_count;

            for i in (0..(SAH_NUM_BINS - 2)).rev() {
                if bins[i + 1].count > 0 {
                    acc_bounds = if acc_count > 0 {
                        Aabb::merge(&acc_bounds, &bins[i + 1].bounds)
                    } else {
                        bins[i + 1].bounds
                    };
                }
                acc_count += bins[i + 1].count;
                right_area[i] = if acc_count > 0 { acc_bounds.surface_area() } else { 0.0 };
                right_count[i] = acc_count;
            }
        }

        // Evaluate SAH cost at each split position
        for i in 0..(SAH_NUM_BINS - 1) {
            if left_count[i] == 0 || right_count[i] == 0 {
                continue;
            }
            let cost =
                left_area[i] * left_count[i] as f32 + right_area[i] * right_count[i] as f32;
            if cost < best_cost {
                best_cost = cost;
                best_axis = axis;
                best_split = left_count[i];
            }
        }
    }

    // Compare SAH cost against leaf cost
    if best_cost < f32::MAX && best_cost / parent_area < leaf_cost {
        Some((best_axis, best_split))
    } else {
        None
    }
}

fn centroid_axis(aabb: &Aabb, axis: usize) -> f32 {
    let c = aabb.centroid();
    match axis {
        0 => c.x,
        1 => c.y,
        _ => c.z,
    }
}

#[derive(Clone, Copy)]
struct Bin {
    bounds: Aabb,
    count: usize,
}

impl Bin {
    fn empty() -> Self {
        Bin {
            bounds: Aabb::new(
                super::math::Vec3::new(f32::MAX, f32::MAX, f32::MAX),
                super::math::Vec3::new(f32::MIN, f32::MIN, f32::MIN),
            ),
            count: 0,
        }
    }
}
