use super::aabb::Aabb;
use super::geometry::{HitRecord, SceneObject};
use super::math::Ray;

/// A node in the BVH tree.
pub enum BvhNode {
    Leaf {
        object_index: usize,
        bounds: Aabb,
    },
    Interior {
        left: Box<BvhNode>,
        right: Box<BvhNode>,
        bounds: Aabb,
    },
}

impl BvhNode {
    /// Build a BVH from a list of scene objects.
    /// `indices` is a mutable slice of object indices to partition.
    pub fn build(objects: &[SceneObject], indices: &mut [usize]) -> Self {
        if indices.len() == 1 {
            let idx = indices[0];
            return BvhNode::Leaf {
                object_index: idx,
                bounds: objects[idx].aabb(),
            };
        }

        // Compute combined AABB of all objects in this subset
        let combined = indices.iter().fold(objects[indices[0]].aabb(), |acc, &i| {
            Aabb::merge(&acc, &objects[i].aabb())
        });

        let axis = combined.longest_axis();
        let mid = combined.centroid();
        let split_value = match axis {
            0 => mid.x,
            1 => mid.y,
            _ => mid.z,
        };

        // Partition indices by centroid position along the split axis
        let centroid_component = |i: usize| -> f32 {
            let c = objects[i].aabb().centroid();
            match axis {
                0 => c.x,
                1 => c.y,
                _ => c.z,
            }
        };

        indices.sort_by(|&a, &b| {
            centroid_component(a)
                .partial_cmp(&centroid_component(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Find split point: first index where centroid >= midpoint
        let split_pos = indices
            .iter()
            .position(|&i| centroid_component(i) >= split_value)
            .unwrap_or(1) // fallback: at least 1 in left
            .max(1) // ensure left has at least 1
            .min(indices.len() - 1); // ensure right has at least 1

        let (left_indices, right_indices) = indices.split_at_mut(split_pos);

        let left = Box::new(BvhNode::build(objects, left_indices));
        let right = Box::new(BvhNode::build(objects, right_indices));

        BvhNode::Interior {
            bounds: combined,
            left,
            right,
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
            BvhNode::Leaf { object_index, .. } => objects[*object_index].hit(ray, t_min, t_max),
            BvhNode::Interior { left, right, .. } => {
                let hit_left = left.hit(ray, t_min, t_max, objects);
                let new_t_max = hit_left.as_ref().map_or(t_max, |h| h.t);
                let hit_right = right.hit(ray, t_min, new_t_max, objects);
                hit_right.or(hit_left)
            }
        }
    }
}
