use crate::core::environment::EnvironmentMap;
use crate::core::math::Vec3;
use crate::core::sampling;

use super::types::MetalEnvAlias;
use crate::gpu::f32_to_f16;

pub fn oct_uv_to_dir_and_qlen(u: f32, v: f32) -> (Vec3, f32) {
    let mut px = u * 2.0 - 1.0;
    let mut py = v * 2.0 - 1.0;
    let y = 1.0 - px.abs() - py.abs();
    if y < 0.0 {
        let t = -y;
        px += if px >= 0.0 { -t } else { t };
        py += if py >= 0.0 { -t } else { t };
    }
    let q = Vec3::new(px, y, py);
    let q_len = q.length();
    (q / q_len, q_len)
}

pub fn build_octahedral_alias_table(env: &EnvironmentMap, w: u32, h: u32) -> Vec<MetalEnvAlias> {
    let n = (w * h) as usize;
    let mut weights = vec![0.0_f64; n];
    let mut total = 0.0_f64;

    const SUB: usize = 4;
    let inv_sub = 1.0 / SUB as f32;

    for ty in 0..h {
        for tx in 0..w {
            let mut cell_w = 0.0_f64;
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let u = (tx as f32 + (sx as f32 + 0.5) * inv_sub) / w as f32;
                    let v = (ty as f32 + (sy as f32 + 0.5) * inv_sub) / h as f32;
                    let (dir, q_len) = oct_uv_to_dir_and_qlen(u, v);
                    let c = env.sample(dir, 0.0);
                    let lum = (0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()).max(0.0) as f64;
                    let q3 = (q_len as f64).powi(3);
                    cell_w += lum / q3.max(1e-9);
                }
            }
            let w_val = cell_w / (SUB * SUB) as f64;
            weights[(ty * w + tx) as usize] = w_val;
            total += w_val;
        }
    }

    // A 0.1% uniform floor keeps every cell strictly in FP16 normal range while remaining unbiased.
    let floor = (total / n as f64).max(1e-6) * 1e-3;
    for w_val in &mut weights {
        *w_val += floor;
    }

    let vose = sampling::build_vose_alias(&weights);
    let scale = (n as f64) * 0.25;
    let pmf_f16: Vec<u16> = vose
        .iter()
        .map(|e| f32_to_f16((e.pmf * scale) as f32))
        .collect();

    vose.iter()
        .enumerate()
        .map(|(i, e)| MetalEnvAlias {
            accept_prob_u16: (e.accept_prob.clamp(0.0, 1.0) * 65535.0).round() as u16,
            alias_idx: e.alias as u16,
            pmf_scaled: pmf_f16[i],
            alias_pmf_scaled: pmf_f16[e.alias],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::f16_to_f32;
    use crate::gpu::metal::types::OCT_ALIAS_SIZE;

    #[test]
    fn octahedral_alias_table_is_normalized_and_unbiased() {
        let env =
            EnvironmentMap::load("assets/env_maps/kloofendal_48d_partly_cloudy_puresky_1k.hdr")
                .expect("bundled HDR asset should load");
        let w = OCT_ALIAS_SIZE;
        let h = OCT_ALIAS_SIZE;
        let table = build_octahedral_alias_table(&env, w, h);
        let n = (w * h) as usize;
        assert_eq!(table.len(), n);

        let inv_scale = 4.0 / n as f64;
        let mut pmf_sum = 0.0_f64;
        for entry in &table {
            let alias_idx = entry.alias_idx as usize;
            assert!(alias_idx < n);
            let pmf_s = f16_to_f32(entry.pmf_scaled);
            let alias_pmf_s = f16_to_f32(entry.alias_pmf_scaled);
            assert!(pmf_s > 0.0 && pmf_s.is_finite());
            assert_eq!(alias_pmf_s, f16_to_f32(table[alias_idx].pmf_scaled));
            pmf_sum += pmf_s as f64 * inv_scale;
        }
        assert!((pmf_sum - 1.0).abs() < 5e-3);

        // d_omega / d_uv = 4 / q_len^3 and p(omega) = pmf * (N / 4) * q_len^3.
        let mut solid_angle_integral = 0.0_f64;
        let d_uv = 1.0 / n as f64;
        for ty in 0..h {
            for tx in 0..w {
                let u = (tx as f32 + 0.5) / w as f32;
                let v = (ty as f32 + 0.5) / h as f32;
                let (_dir, q_len) = oct_uv_to_dir_and_qlen(u, v);
                let q3 = (q_len as f64).powi(3);
                let p_omega = f16_to_f32(table[(ty * w + tx) as usize].pmf_scaled) as f64 * q3;
                solid_angle_integral += p_omega * (4.0 / q3) * d_uv;
            }
        }
        assert!((solid_angle_integral - 1.0).abs() < 5e-3);
    }
}
