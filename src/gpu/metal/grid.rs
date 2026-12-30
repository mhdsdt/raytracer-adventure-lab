use crate::core::aabb::Aabb;
use crate::core::math::Vec3;

const MAX_GRID_CELLS: usize = 4096;
const MAX_CELL_PRIMS: usize = 255;

pub struct BuiltGrid {
    pub min: Vec3,
    pub max: Vec3,
    pub cell_sz: Vec3,
    pub inv_cell: Vec3,
    pub dims: [u32; 3],
    pub cells: Vec<u32>,
    pub cell_spheres: Vec<[f32; 4]>,
    pub cell_ids: Vec<u16>,
    pub tri_cells: Vec<u32>,
    pub tri_refs: Vec<u16>,
}

pub fn build_uniform_grid(
    raw_spheres: &[[f32; 4]],
    sphere_aabbs: &[Aabb],
    tri_aabbs: &[Aabb],
) -> anyhow::Result<BuiltGrid> {
    let mut bounds = Aabb::EMPTY;
    for bb in sphere_aabbs.iter().chain(tri_aabbs.iter()) {
        bounds.expand(bb);
    }

    let pad = 1e-3_f32;
    let gmin = Vec3::new(bounds.min.x - pad, bounds.min.y - pad, bounds.min.z - pad);
    let gmax = Vec3::new(bounds.max.x + pad, bounds.max.y + pad, bounds.max.z + pad);
    let extent = Vec3::new(
        (gmax.x - gmin.x).max(1e-3),
        (gmax.y - gmin.y).max(1e-3),
        (gmax.z - gmin.z).max(1e-3),
    );

    let total_prims = (sphere_aabbs.len() + tri_aabbs.len()).max(1) as f32;
    let [nx, ny, nz] = choose_grid_dims(extent, total_prims);

    let cell_sz = Vec3::new(
        extent.x / nx as f32,
        extent.y / ny as f32,
        extent.z / nz as f32,
    );
    let inv_cell = Vec3::new(1.0 / cell_sz.x, 1.0 / cell_sz.y, 1.0 / cell_sz.z);

    let total_cells = nx * ny * nz;
    let mut sph_buckets: Vec<Vec<u16>> = vec![Vec::new(); total_cells];
    let mut tri_buckets: Vec<Vec<u16>> = vec![Vec::new(); total_cells];

    bin_aabbs(sphere_aabbs, gmin, inv_cell, [nx, ny, nz], &mut sph_buckets);
    bin_aabbs(tri_aabbs, gmin, inv_cell, [nx, ny, nz], &mut tri_buckets);

    let mut cells = Vec::with_capacity(total_cells);
    let mut cell_spheres = Vec::new();
    let mut cell_ids = Vec::new();
    let mut tri_cells = Vec::with_capacity(total_cells);
    let mut tri_refs = Vec::new();

    for cell_i in 0..total_cells {
        let sb = &sph_buckets[cell_i];
        let tb = &tri_buckets[cell_i];
        let s_off = cell_spheres.len();
        let s_cnt = sb.len().min(MAX_CELL_PRIMS) as u32;
        let t_cnt = tb.len().min(MAX_CELL_PRIMS) as u32;
        if s_off > u16::MAX as usize {
            anyhow::bail!(
                "Uniform grid sphere reference offset {} exceeds 16-bit limit",
                s_off
            );
        }

        // Empty cells encode strictly 0 so traversal skips them with a single branch.
        cells.push(if s_cnt == 0 && t_cnt == 0 {
            0
        } else {
            (t_cnt << 24) | (s_cnt << 16) | (s_off as u32)
        });
        for &si in sb.iter().take(MAX_CELL_PRIMS) {
            cell_spheres.push(raw_spheres[si as usize]);
            cell_ids.push(si);
        }

        let t_off = tri_refs.len();
        if t_off > u16::MAX as usize {
            anyhow::bail!(
                "Uniform grid triangle reference offset {} exceeds 16-bit limit",
                t_off
            );
        }
        tri_cells.push((t_cnt << 16) | (t_off as u32));
        for &ti in tb.iter().take(MAX_CELL_PRIMS) {
            tri_refs.push(ti);
        }
    }

    Ok(BuiltGrid {
        min: gmin,
        max: gmax,
        cell_sz,
        inv_cell,
        dims: [nx as u32, ny as u32, nz as u32],
        cells,
        cell_spheres,
        cell_ids,
        tri_cells,
        tri_refs,
    })
}

fn choose_grid_dims(extent: Vec3, total_prims: f32) -> [usize; 3] {
    // Collapse thin planar scatters into a 2D XZ grid so traversal needs 1 branch/step.
    let (mut nx, mut ny, mut nz) = if extent.y <= extent.x.max(extent.z) * 0.10 {
        let area = extent.x * extent.z;
        let target_2d = (total_prims * 2.5).clamp(64.0, MAX_GRID_CELLS as f32);
        let d2 = (target_2d / area).sqrt();
        (
            (extent.x * d2).round().clamp(1.0, 64.0) as usize,
            1usize,
            (extent.z * d2).round().clamp(1.0, 64.0) as usize,
        )
    } else {
        let vol = extent.x * extent.y * extent.z;
        let target_cells = (total_prims * 10.0).min(MAX_GRID_CELLS as f32);
        let density = (target_cells / vol).cbrt();
        (
            (extent.x * density).round().clamp(1.0, 48.0) as usize,
            (extent.y * density).round().clamp(1.0, 48.0) as usize,
            (extent.z * density).round().clamp(1.0, 48.0) as usize,
        )
    };

    while nx * ny * nz > MAX_GRID_CELLS {
        if nx >= ny && nx >= nz && nx > 1 {
            nx -= 1;
        } else if nz >= ny && nz > 1 {
            nz -= 1;
        } else if ny > 1 {
            ny -= 1;
        } else {
            break;
        }
    }
    [nx, ny, nz]
}

fn bin_aabbs(
    aabbs: &[Aabb],
    gmin: Vec3,
    inv_cell: Vec3,
    [nx, ny, nz]: [usize; 3],
    buckets: &mut [Vec<u16>],
) {
    let eps = 1e-3_f32;
    for (i, bb) in aabbs.iter().enumerate() {
        let x0 = (((bb.min.x - eps - gmin.x) * inv_cell.x).floor() as isize)
            .clamp(0, nx as isize - 1) as usize;
        let y0 = (((bb.min.y - eps - gmin.y) * inv_cell.y).floor() as isize)
            .clamp(0, ny as isize - 1) as usize;
        let z0 = (((bb.min.z - eps - gmin.z) * inv_cell.z).floor() as isize)
            .clamp(0, nz as isize - 1) as usize;
        let x1 = (((bb.max.x + eps - gmin.x) * inv_cell.x).floor() as isize)
            .clamp(0, nx as isize - 1) as usize;
        let y1 = (((bb.max.y + eps - gmin.y) * inv_cell.y).floor() as isize)
            .clamp(0, ny as isize - 1) as usize;
        let z1 = (((bb.max.z + eps - gmin.z) * inv_cell.z).floor() as isize)
            .clamp(0, nz as isize - 1) as usize;

        for iy in y0..=y1 {
            for iz in z0..=z1 {
                for ix in x0..=x1 {
                    buckets[(iy * nz + iz) * nx + ix].push(i as u16);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_scatter_collapses_to_2d_and_zero_encodes_empty_cells() {
        let mut raw = Vec::new();
        let mut aabbs = Vec::new();
        for ix in -4..=4 {
            for iz in -4..=4 {
                let c = Vec3::new(ix as f32 * 2.0, 0.2, iz as f32 * 2.0);
                let r = 0.2_f32;
                raw.push([c.x, c.y, c.z, r * r]);
                aabbs.push(Aabb::new(c - Vec3::new(r, r, r), c + Vec3::new(r, r, r)));
            }
        }
        let grid = build_uniform_grid(&raw, &aabbs, &[]).unwrap();
        assert_eq!(grid.dims[1], 1);
        assert!(grid.cells.contains(&0));

        let mut seen = vec![false; raw.len()];
        for &id in &grid.cell_ids {
            seen[id as usize] = true;
        }
        assert!(seen.into_iter().all(|v| v));
    }

    #[test]
    fn volumetric_scatter_builds_3d_grid() {
        let raw = [
            [0.0, 0.0, 0.0, 0.25],
            [5.0, 5.0, 5.0, 0.25],
            [-5.0, -5.0, -5.0, 0.25],
        ];
        let aabbs: Vec<Aabb> = raw
            .iter()
            .map(|s| {
                let c = Vec3::new(s[0], s[1], s[2]);
                let r = Vec3::new(0.5, 0.5, 0.5);
                Aabb::new(c - r, c + r)
            })
            .collect();
        let grid = build_uniform_grid(&raw, &aabbs, &[]).unwrap();
        assert!(grid.dims[0] > 1 && grid.dims[1] > 1 && grid.dims[2] > 1);
    }
}
