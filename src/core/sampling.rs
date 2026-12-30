use std::f32::consts::PI;

use rand::Rng;

use super::math::{Color, Vec3};

pub const MIN_GGX_ALPHA: f32 = 0.0025;

#[derive(Debug, Clone, Copy)]
pub struct VoseAliasEntry {
    pub accept_prob: f64,
    pub alias: usize,
    pub pmf: f64,
}

/// Build an O(1) Vose alias table from non-negative unnormalized weights.
pub fn build_vose_alias(weights: &[f64]) -> Vec<VoseAliasEntry> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }

    let total: f64 = weights.iter().copied().sum();
    let inv_total = if total > 0.0 {
        1.0 / total
    } else {
        1.0 / n as f64
    };

    let mut pmf = vec![0.0_f64; n];
    let mut scaled = vec![0.0_f64; n];
    let mut small = Vec::with_capacity(n);
    let mut large = Vec::with_capacity(n);

    for i in 0..n {
        let p = if total > 0.0 {
            weights[i] * inv_total
        } else {
            inv_total
        };
        pmf[i] = p;
        let s = p * n as f64;
        scaled[i] = s;
        if s < 1.0 {
            small.push(i);
        } else {
            large.push(i);
        }
    }

    let mut table = vec![
        VoseAliasEntry {
            accept_prob: 1.0,
            alias: 0,
            pmf: 0.0,
        };
        n
    ];

    while let Some(l) = small.pop() {
        let Some(g) = large.pop() else {
            table[l] = VoseAliasEntry {
                accept_prob: 1.0,
                alias: l,
                pmf: pmf[l],
            };
            break;
        };
        table[l] = VoseAliasEntry {
            accept_prob: scaled[l].clamp(0.0, 1.0),
            alias: g,
            pmf: pmf[l],
        };
        scaled[g] = (scaled[g] + scaled[l]) - 1.0;
        if scaled[g] < 1.0 {
            small.push(g);
        } else {
            large.push(g);
        }
    }

    for i in large.into_iter().chain(small) {
        table[i] = VoseAliasEntry {
            accept_prob: 1.0,
            alias: i,
            pmf: pmf[i],
        };
    }

    table
}

/// Branchless orthonormal basis around unit vector `n` (Duff et al. 2017).
#[inline]
pub fn make_onb(n: Vec3) -> (Vec3, Vec3, Vec3) {
    let s = if n.z < 0.0 { -1.0 } else { 1.0 };
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    let t = Vec3::new(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    let bit = Vec3::new(b, s + n.y * n.y * a, -n.y);
    (t, bit, n)
}

#[inline]
pub fn local_to_world(v: Vec3, t: Vec3, b: Vec3, n: Vec3) -> Vec3 {
    t * v.x + b * v.y + n * v.z
}

#[inline]
pub fn world_to_local(v: Vec3, t: Vec3, b: Vec3, n: Vec3) -> Vec3 {
    Vec3::new(v.dot(t), v.dot(b), v.dot(n))
}

pub fn sample_cosine_hemisphere<R: Rng>(normal: Vec3, rng: &mut R) -> Vec3 {
    let r1: f32 = rng.gen();
    let r2: f32 = rng.gen();
    let phi = 2.0 * PI * r1;
    let r = r2.sqrt();
    let z = (1.0 - r2).max(0.0).sqrt();
    let (t, b, n) = make_onb(normal);
    local_to_world(Vec3::new(r * phi.cos(), r * phi.sin(), z), t, b, n).normalized()
}

#[inline]
pub fn ggx_alpha(roughness: f32) -> f32 {
    (roughness * roughness).max(MIN_GGX_ALPHA)
}

#[inline]
pub fn fresnel_schlick_metal(f0: Color, cos_theta: f32) -> Color {
    let m = (1.0 - cos_theta.clamp(0.0, 1.0)).powi(5);
    Color::rgb(
        f0.r() + (1.0 - f0.r()) * m,
        f0.g() + (1.0 - f0.g()) * m,
        f0.b() + (1.0 - f0.b()) * m,
    )
}

#[inline]
pub fn smith_lambda(ndotv: f32, alpha: f32) -> f32 {
    let ndotv = ndotv.max(1e-4);
    let a2 = alpha * alpha;
    let cos2 = ndotv * ndotv;
    let tan2 = (1.0 - cos2).max(0.0) / cos2;
    0.5 * (-1.0 + (1.0 + a2 * tan2).sqrt())
}

#[inline]
pub fn ggx_ndf(ndoth: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d).max(1e-12)
}

/// Sample GGX distribution of visible normals (Heitz 2018) in tangent space (`ve.z > 0`).
pub fn sample_ggx_vndf<R: Rng>(ve: Vec3, alpha: f32, rng: &mut R) -> Vec3 {
    let vh = Vec3::new(alpha * ve.x, alpha * ve.y, ve.z).normalized();
    let lensq = vh.x * vh.x + vh.y * vh.y;
    let t1 = if lensq > 0.0 {
        Vec3::new(-vh.y, vh.x, 0.0) / lensq.sqrt()
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let t2 = vh.cross(t1);

    let r = rng.gen::<f32>().sqrt();
    let phi = 2.0 * PI * rng.gen::<f32>();
    let t_1 = r * phi.cos();
    let mut t_2 = r * phi.sin();
    let s = 0.5 * (1.0 + vh.z);
    t_2 = (1.0 - s) * (1.0 - t_1 * t_1).max(0.0).sqrt() + s * t_2;

    let nh = t1 * t_1 + t2 * t_2 + vh * (1.0 - t_1 * t_1 - t_2 * t_2).max(0.0).sqrt();
    Vec3::new(alpha * nh.x, alpha * nh.y, nh.z.max(0.0)).normalized()
}

pub fn eval_ggx_brdf_and_pdf(
    albedo: Color,
    roughness: f32,
    n: Vec3,
    v: Vec3,
    l: Vec3,
) -> (Color, f32) {
    let ndotv = n.dot(v);
    let ndotl = n.dot(l);
    if ndotv <= 1e-4 || ndotl <= 1e-4 {
        return (Color::BLACK, 0.0);
    }
    let h = (v + l).normalized();
    let ndoth = n.dot(h).max(0.0);
    let vdoth = v.dot(h).max(0.0);
    if ndoth <= 0.0 {
        return (Color::BLACK, 0.0);
    }

    let alpha = ggx_alpha(roughness);
    let d = ggx_ndf(ndoth, alpha);
    let lv = smith_lambda(ndotv, alpha);
    let ll = smith_lambda(ndotl, alpha);
    let g1_v = 1.0 / (1.0 + lv);
    let g2 = 1.0 / (1.0 + lv + ll);
    let f = fresnel_schlick_metal(albedo, vdoth);

    let inv_4ndotv = 1.0 / (4.0 * ndotv);
    let brdf_cos = f * (g2 * d * inv_4ndotv);
    let pdf = g1_v * d * inv_4ndotv;
    (brdf_cos, pdf)
}

/// Taylor expansion for small subtended solid angles avoids f32 catastrophic cancellation.
#[inline]
pub fn sphere_one_minus_cos_max(dist_sq: f32, radius: f32) -> f32 {
    let sin2_max = (radius * radius) / dist_sq;
    if sin2_max >= 1.0 {
        1.0
    } else if sin2_max < 1e-4 {
        0.5 * sin2_max + 0.125 * sin2_max * sin2_max
    } else {
        1.0 - (1.0 - sin2_max).sqrt()
    }
}

#[inline]
pub fn sphere_solid_angle_pdf(origin: Vec3, center: Vec3, radius: f32) -> f32 {
    let dist_sq = (center - origin).length_squared();
    if dist_sq <= radius * radius {
        return 0.0;
    }
    let one_minus_cos = sphere_one_minus_cos_max(dist_sq, radius);
    1.0 / (2.0 * PI * one_minus_cos).max(1e-12)
}

pub fn sample_sphere_cone<R: Rng>(
    origin: Vec3,
    center: Vec3,
    radius: f32,
    rng: &mut R,
) -> Option<(Vec3, f32, f32)> {
    let to_center = center - origin;
    let dist_sq = to_center.length_squared();
    let r_sq = radius * radius;
    if dist_sq <= r_sq {
        return None;
    }

    let one_minus_cos = sphere_one_minus_cos_max(dist_sq, radius);
    let pdf = 1.0 / (2.0 * PI * one_minus_cos).max(1e-12);

    let r1: f32 = rng.gen();
    let r2: f32 = rng.gen();
    let cos_theta = 1.0 - r1 * one_minus_cos;
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let phi = 2.0 * PI * r2;

    let w = to_center / dist_sq.sqrt();
    let (t, b, n) = make_onb(w);
    let dir = local_to_world(
        Vec3::new(phi.cos() * sin_theta, phi.sin() * sin_theta, cos_theta),
        t,
        b,
        n,
    )
    .normalized();

    let proj = to_center.dot(dir);
    let disc = proj * proj - (dist_sq - r_sq);
    if disc < 0.0 {
        return None;
    }
    let t_hit = proj - disc.sqrt();
    if t_hit <= 0.0 {
        return None;
    }

    Some((dir, t_hit, pdf))
}

#[inline]
pub fn power_heuristic(pdf_a: f32, pdf_b: f32) -> f32 {
    let a2 = pdf_a * pdf_a;
    let b2 = pdf_b * pdf_b;
    let denom = a2 + b2;
    if denom > 0.0 {
        a2 / denom
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn onb_is_orthonormal_at_poles_and_general_normals() {
        let normals = [
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, -2.0, 3.0).normalized(),
        ];
        for n in normals {
            let (t, b, nn) = make_onb(n);
            assert!((t.length() - 1.0).abs() < 1e-5);
            assert!((b.length() - 1.0).abs() < 1e-5);
            assert!(t.dot(b).abs() < 1e-5);
            assert!(t.dot(nn).abs() < 1e-5);
            assert!(b.dot(nn).abs() < 1e-5);

            let v = Vec3::new(0.3, -0.7, 0.6);
            let roundtrip = local_to_world(world_to_local(v, t, b, nn), t, b, nn);
            assert!((roundtrip - v).length() < 1e-5);
        }
    }

    #[test]
    fn vose_alias_preserves_target_distribution() {
        let weights = [1.0, 4.0, 2.0, 13.0];
        let table = build_vose_alias(&weights);
        let n = table.len();
        let mut recovered = vec![0.0_f64; n];
        for (i, e) in table.iter().enumerate() {
            assert!((0.0..=1.0).contains(&e.accept_prob));
            assert!(e.alias < n);
            recovered[i] += e.accept_prob / n as f64;
            recovered[e.alias] += (1.0 - e.accept_prob) / n as f64;
        }
        let sum: f64 = weights.iter().sum();
        for i in 0..n {
            let expected = weights[i] / sum;
            assert!((recovered[i] - expected).abs() < 1e-12);
            assert!((table[i].pmf - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn cosine_and_sphere_cone_and_mis_invariants() {
        let mut rng = ChaCha8Rng::seed_from_u64(7);
        let n = Vec3::UP;
        let mut cos_sum = 0.0_f64;
        for _ in 0..2000 {
            let d = sample_cosine_hemisphere(n, &mut rng);
            assert!(d.dot(n) >= 0.0);
            cos_sum += d.dot(n) as f64;
        }
        let mean_cos = cos_sum / 2000.0;
        assert!((mean_cos - 2.0 / 3.0).abs() < 0.03);

        // Continuity across Taylor threshold sin^2 = 1e-4
        let below = sphere_one_minus_cos_max(10001.0, 1.0);
        let above = sphere_one_minus_cos_max(9999.0, 1.0);
        assert!((below - above).abs() < 1e-7);

        let origin = Vec3::ZERO;
        let center = Vec3::new(0.0, 5.0, 0.0);
        let radius = 1.0;
        for _ in 0..64 {
            let (dir, t_hit, pdf) = sample_sphere_cone(origin, center, radius, &mut rng).unwrap();
            assert!(pdf > 0.0);
            let p = origin + dir * t_hit;
            assert!(((p - center).length() - radius).abs() < 1e-3);
        }

        let w = power_heuristic(0.3, 0.7) + power_heuristic(0.7, 0.3);
        assert!((w - 1.0).abs() < 1e-6);
    }
}
