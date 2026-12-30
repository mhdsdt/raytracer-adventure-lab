const PI: f32 = 3.14159265358979323846;
const TWO_PI: f32 = 6.28318530717958647692;
const SHADOW_EPSILON: f32 = 0.001;
const TRIANGLE_EPSILON: f32 = 1e-7;
const RAY_ORIGIN_BIAS: f32 = 1e-4;
const FIREFLY_CLAMP: f32 = 20.0;
const MIN_BOUNCES_BEFORE_RR: u32 = 2u;
const MIN_GGX_ALPHA: f32 = 0.0025;
const BVH_STACK_SIZE: u32 = 32u;
const MISS_T: f32 = 1e30;

const MAT_DIFFUSE: u32 = 0u;
const MAT_SPECULAR: u32 = 1u;
const MAT_GLOSSY: u32 = 2u;
const MAT_EMISSIVE: u32 = 3u;
const MAT_DIELECTRIC: u32 = 4u;

const TEX_SOLID: u32 = 0u;
const TONEMAP_ACES: u32 = 0u;

struct Light {
    center_radius: vec4f,
    emission: vec3f,
    sphere_index: u32,
};

struct Uniforms {
    camera_pos: vec4f,
    camera_forward: vec4f,
    camera_right: vec4f,
    camera_up: vec4f,
    image_size: vec2u,
    sample_index: u32,
    samples_per_dispatch: u32,
    max_bounces: u32,
    tonemapper: u32,
    total_samples: u32,
    light_count: u32,
    fov: f32,
    aperture_radius: f32,
    focus_distance: f32,
    exposure: f32,
    env_map_size: vec2u,
    has_env_map: u32,
    env_rotation: f32,
    lights: array<Light, 16>,
};

struct Sphere {
    center_radius: vec4f,
    material_index: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

struct TriGeom {
    v0: vec3f,
    material_index: u32,
    e1: vec3f,
    has_normals: u32,
    e2: vec3f,
    _pad: u32,
};

struct TriNormals {
    n0: vec4f,
    n1: vec4f,
    n2: vec4f,
};

struct Material {
    albedo: vec3f,
    material_type: u32,
    emission: vec3f,
    emission_intensity: f32,
    roughness: f32,
    ior: f32,
    checker_scale: f32,
    texture_type: u32,
    checker_color_b: vec3f,
    _pad: u32,
};

struct BvhNode {
    bbox_min: vec3f,
    left_or_first: u32,
    bbox_max: vec3f,
    right_or_neg_count: i32,
};

struct PrimRef {
    prim_type: u32,
    prim_index: u32,
};

struct EnvAlias {
    accept_prob: f32,
    alias_idx: u32,
    pmf: f32,
    _pad: u32,
};

struct Ray {
    origin: vec3f,
    direction: vec3f,
};

struct HitRecord {
    point: vec3f,
    normal: vec3f,
    t: f32,
    front_face: bool,
    material_index: u32,
    prim_type: u32,
    prim_index: u32,
    hit: bool,
};

struct ScatterResult {
    ray: Ray,
    attenuation: vec3f,
    pdf: f32,
    is_delta: bool,
    scattered: bool,
};

struct BrdfEval {
    brdf_cos: vec3f,
    pdf: f32,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var<storage, read> spheres: array<Sphere>;
@group(0) @binding(2) var<storage, read> tri_geom: array<TriGeom>;
@group(0) @binding(3) var<storage, read> materials: array<Material>;
@group(0) @binding(4) var<storage, read> bvh_nodes: array<BvhNode>;
@group(0) @binding(5) var<storage, read> prim_refs: array<PrimRef>;
@group(0) @binding(6) var<storage, read_write> accumulation: array<vec4f>;
@group(0) @binding(7) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(8) var env_map: texture_2d<f32>;
@group(0) @binding(9) var env_sampler: sampler;
@group(0) @binding(10) var<storage, read> tri_normals: array<TriNormals>;
@group(0) @binding(11) var<storage, read> env_alias: array<EnvAlias>;

var<private> rng_state: u32;

fn pcg_hash(input: u32) -> u32 {
    let state = input * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rand() -> f32 {
    rng_state = pcg_hash(rng_state);
    return f32(rng_state) * 2.3283064365386963e-10;
}

fn make_onb(n: vec3f) -> mat3x3f {
    let s = select(1.0, -1.0, n.z < 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    let t = vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    let bit = vec3f(b, s + n.y * n.y * a, -n.y);
    return mat3x3f(t, bit, n);
}

fn sample_cosine_hemisphere(normal: vec3f) -> vec3f {
    let r1 = rand();
    let r2 = rand();
    let phi = TWO_PI * r1;
    let r = sqrt(r2);
    let local_dir = vec3f(r * cos(phi), r * sin(phi), sqrt(max(0.0, 1.0 - r2)));
    return normalize(make_onb(normal) * local_dir);
}

fn random_in_disk() -> vec2f {
    let angle = TWO_PI * rand();
    let radius = sqrt(rand());
    return vec2f(cos(angle) * radius, sin(angle) * radius);
}

fn power_heuristic(pdf_a: f32, pdf_b: f32) -> f32 {
    let a2 = pdf_a * pdf_a;
    let b2 = pdf_b * pdf_b;
    let denom = a2 + b2;
    return select(0.0, a2 / denom, denom > 0.0);
}

fn ggx_alpha(roughness: f32) -> f32 {
    return max(roughness * roughness, MIN_GGX_ALPHA);
}

fn fresnel_schlick_metal(f0: vec3f, cos_theta: f32) -> vec3f {
    let m = pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
    return f0 + (vec3f(1.0) - f0) * m;
}

fn smith_lambda(ndotv: f32, alpha: f32) -> f32 {
    let nv = max(ndotv, 1e-4);
    let a2 = alpha * alpha;
    let cos2 = nv * nv;
    let tan2 = max(0.0, 1.0 - cos2) / cos2;
    return 0.5 * (-1.0 + sqrt(1.0 + a2 * tan2));
}

fn ggx_ndf(ndoth: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1e-12);
}

fn sample_ggx_vndf(ve: vec3f, alpha: f32) -> vec3f {
    let vh = normalize(vec3f(alpha * ve.x, alpha * ve.y, ve.z));
    let lensq = vh.x * vh.x + vh.y * vh.y;
    let t1 = select(
        vec3f(1.0, 0.0, 0.0),
        vec3f(-vh.y, vh.x, 0.0) * inverseSqrt(lensq),
        lensq > 0.0,
    );
    let t2 = cross(vh, t1);

    let r = sqrt(rand());
    let phi = TWO_PI * rand();
    let t_1 = r * cos(phi);
    var t_2 = r * sin(phi);
    let s = 0.5 * (1.0 + vh.z);
    t_2 = (1.0 - s) * sqrt(max(0.0, 1.0 - t_1 * t_1)) + s * t_2;

    let nh = t1 * t_1 + t2 * t_2 + vh * sqrt(max(0.0, 1.0 - t_1 * t_1 - t_2 * t_2));
    return normalize(vec3f(alpha * nh.x, alpha * nh.y, max(0.0, nh.z)));
}

fn generate_ray(pixel: vec2u) -> Ray {
    let jitter_x = rand();
    let jitter_y = rand();

    let half_height = tan(uniforms.fov * 0.5);
    let aspect = f32(uniforms.image_size.x) / f32(uniforms.image_size.y);
    let half_width = half_height * aspect;

    let u = (2.0 * (f32(pixel.x) + jitter_x) / f32(uniforms.image_size.x) - 1.0) * half_width;
    let v = (1.0 - 2.0 * (f32(pixel.y) + jitter_y) / f32(uniforms.image_size.y)) * half_height;

    let forward = uniforms.camera_forward.xyz;
    let right = uniforms.camera_right.xyz;
    let up = uniforms.camera_up.xyz;
    let ray_dir = normalize(forward + right * u + up * v);

    if uniforms.aperture_radius <= 0.0 {
        return Ray(uniforms.camera_pos.xyz, ray_dir);
    }

    let focus_point = uniforms.camera_pos.xyz + ray_dir * (uniforms.focus_distance / dot(ray_dir, forward));
    let lens = random_in_disk();
    let lens_offset = right * (lens.x * uniforms.aperture_radius) + up * (lens.y * uniforms.aperture_radius);
    let new_origin = uniforms.camera_pos.xyz + lens_offset;
    return Ray(new_origin, normalize(focus_point - new_origin));
}

fn safe_inv_dir(dir: vec3f) -> vec3f {
    let ax = select(dir.x, select(1e-12, -1e-12, dir.x < 0.0), abs(dir.x) < 1e-12);
    let ay = select(dir.y, select(1e-12, -1e-12, dir.y < 0.0), abs(dir.y) < 1e-12);
    let az = select(dir.z, select(1e-12, -1e-12, dir.z < 0.0), abs(dir.z) < 1e-12);
    return 1.0 / vec3f(ax, ay, az);
}

fn intersect_aabb_dist(origin: vec3f, inv_dir: vec3f, bbox_min: vec3f, bbox_max: vec3f, t_min: f32, t_max: f32) -> f32 {
    let t0s = (bbox_min - origin) * inv_dir;
    let t1s = (bbox_max - origin) * inv_dir;
    let tsmaller = min(t0s, t1s);
    let tbigger = max(t0s, t1s);
    let tmin_val = max(t_min, max(tsmaller.x, max(tsmaller.y, tsmaller.z)));
    let tmax_val = min(t_max, min(tbigger.x, min(tbigger.y, tbigger.z)));
    return select(MISS_T, tmin_val, tmax_val >= tmin_val);
}

fn intersect_sphere_t(ray: Ray, sphere_idx: u32, t_min: f32, t_max: f32) -> f32 {
    let cr = spheres[sphere_idx].center_radius;
    let oc = ray.origin - cr.xyz;
    let half_b = dot(oc, ray.direction);
    let c = dot(oc, oc) - cr.w * cr.w;
    let disc = half_b * half_b - c;
    if disc < 0.0 {
        return MISS_T;
    }
    let sqrtd = sqrt(disc);
    let root1 = -half_b - sqrtd;
    if root1 >= t_min && root1 <= t_max {
        return root1;
    }
    let root2 = -half_b + sqrtd;
    if root2 >= t_min && root2 <= t_max {
        return root2;
    }
    return MISS_T;
}

fn intersect_triangle_tuv(ray: Ray, tri_idx: u32, t_min: f32, t_max: f32) -> vec3f {
    let g = tri_geom[tri_idx];
    let h = cross(ray.direction, g.e2);
    let a = dot(g.e1, h);
    if abs(a) < TRIANGLE_EPSILON {
        return vec3f(MISS_T, 0.0, 0.0);
    }

    let f = 1.0 / a;
    let s = ray.origin - g.v0;
    let u = f * dot(s, h);
    if u < 0.0 || u > 1.0 {
        return vec3f(MISS_T, 0.0, 0.0);
    }

    let q = cross(s, g.e1);
    let v = f * dot(ray.direction, q);
    if v < 0.0 || u + v > 1.0 {
        return vec3f(MISS_T, 0.0, 0.0);
    }

    let t = f * dot(g.e2, q);
    if t < t_min || t > t_max {
        return vec3f(MISS_T, 0.0, 0.0);
    }
    return vec3f(t, u, v);
}

fn traverse_bvh(ray: Ray, t_min: f32, t_max: f32) -> HitRecord {
    var rec: HitRecord;
    rec.hit = false;

    let inv_dir = safe_inv_dir(ray.direction);
    let root = bvh_nodes[0];
    if intersect_aabb_dist(ray.origin, inv_dir, root.bbox_min, root.bbox_max, t_min, t_max) >= MISS_T {
        return rec;
    }

    var closest_t = t_max;
    var hit_type = 0u;
    var hit_index = 0u;
    var hit_u = 0.0;
    var hit_v = 0.0;
    var found = false;

    var stack: array<u32, 32>;
    var stack_ptr = 0u;
    var cur_idx = 0u;

    loop {
        let node = bvh_nodes[cur_idx];

        if node.right_or_neg_count < 0 {
            let count = u32(-node.right_or_neg_count);
            let leaf_tag = node.left_or_first >> 30u;
            let first = node.left_or_first & 0x3FFFFFFFu;

            if leaf_tag == 1u {
                for (var i = 0u; i < count; i++) {
                    let tri_idx = first + i;
                    let tuv = intersect_triangle_tuv(ray, tri_idx, t_min, closest_t);
                    if tuv.x < closest_t {
                        closest_t = tuv.x;
                        hit_type = 1u;
                        hit_index = tri_idx;
                        hit_u = tuv.y;
                        hit_v = tuv.z;
                        found = true;
                    }
                }
            } else if leaf_tag == 0u {
                for (var i = 0u; i < count; i++) {
                    let sph_idx = first + i;
                    let t = intersect_sphere_t(ray, sph_idx, t_min, closest_t);
                    if t < closest_t {
                        closest_t = t;
                        hit_type = 0u;
                        hit_index = sph_idx;
                        found = true;
                    }
                }
            } else {
                for (var i = 0u; i < count; i++) {
                    let ref_val = prim_refs[first + i];
                    if ref_val.prim_type == 0u {
                        let t = intersect_sphere_t(ray, ref_val.prim_index, t_min, closest_t);
                        if t < closest_t {
                            closest_t = t;
                            hit_type = 0u;
                            hit_index = ref_val.prim_index;
                            found = true;
                        }
                    } else {
                        let tuv = intersect_triangle_tuv(ray, ref_val.prim_index, t_min, closest_t);
                        if tuv.x < closest_t {
                            closest_t = tuv.x;
                            hit_type = 1u;
                            hit_index = ref_val.prim_index;
                            hit_u = tuv.y;
                            hit_v = tuv.z;
                            found = true;
                        }
                    }
                }
            }

            if stack_ptr == 0u {
                break;
            }
            stack_ptr -= 1u;
            cur_idx = stack[stack_ptr];
        } else {
            let left_idx = node.left_or_first;
            let right_idx = u32(node.right_or_neg_count);

            let t_left = intersect_aabb_dist(ray.origin, inv_dir, bvh_nodes[left_idx].bbox_min, bvh_nodes[left_idx].bbox_max, t_min, closest_t);
            let t_right = intersect_aabb_dist(ray.origin, inv_dir, bvh_nodes[right_idx].bbox_min, bvh_nodes[right_idx].bbox_max, t_min, closest_t);

            let hit_left = t_left < closest_t;
            let hit_right = t_right < closest_t;

            if hit_left && hit_right {
                if t_left <= t_right {
                    cur_idx = left_idx;
                    if stack_ptr < BVH_STACK_SIZE {
                        stack[stack_ptr] = right_idx;
                        stack_ptr += 1u;
                    }
                } else {
                    cur_idx = right_idx;
                    if stack_ptr < BVH_STACK_SIZE {
                        stack[stack_ptr] = left_idx;
                        stack_ptr += 1u;
                    }
                }
            } else if hit_left {
                cur_idx = left_idx;
            } else if hit_right {
                cur_idx = right_idx;
            } else {
                if stack_ptr == 0u {
                    break;
                }
                stack_ptr -= 1u;
                cur_idx = stack[stack_ptr];
            }
        }
    }

    if !found {
        return rec;
    }

    let point = ray.origin + ray.direction * closest_t;
    var outward_normal: vec3f;
    var mat_idx: u32;

    if hit_type == 0u {
        let s = spheres[hit_index];
        outward_normal = (point - s.center_radius.xyz) / s.center_radius.w;
        mat_idx = s.material_index;
    } else {
        let g = tri_geom[hit_index];
        let tn = tri_normals[hit_index];
        if g.has_normals == 1u {
            let w = 1.0 - hit_u - hit_v;
            outward_normal = normalize(tn.n0.xyz * w + tn.n1.xyz * hit_u + tn.n2.xyz * hit_v);
        } else {
            outward_normal = tn.n0.xyz;
        }
        mat_idx = g.material_index;
    }

    let front_face = dot(ray.direction, outward_normal) < 0.0;
    rec.point = point;
    rec.normal = select(-outward_normal, outward_normal, front_face);
    rec.t = closest_t;
    rec.front_face = front_face;
    rec.material_index = mat_idx;
    rec.prim_type = hit_type;
    rec.prim_index = hit_index;
    rec.hit = true;
    return rec;
}

fn traverse_bvh_shadow(ray: Ray, t_min: f32, t_max: f32) -> bool {
    if t_max <= t_min {
        return false;
    }
    let inv_dir = safe_inv_dir(ray.direction);
    let root = bvh_nodes[0];
    if intersect_aabb_dist(ray.origin, inv_dir, root.bbox_min, root.bbox_max, t_min, t_max) >= MISS_T {
        return false;
    }

    var stack: array<u32, 32>;
    var stack_ptr = 0u;
    var cur_idx = 0u;

    loop {
        let node = bvh_nodes[cur_idx];

        if node.right_or_neg_count < 0 {
            let count = u32(-node.right_or_neg_count);
            let leaf_tag = node.left_or_first >> 30u;
            let first = node.left_or_first & 0x3FFFFFFFu;

            if leaf_tag == 1u {
                for (var i = 0u; i < count; i++) {
                    if intersect_triangle_tuv(ray, first + i, t_min, t_max).x < MISS_T {
                        return true;
                    }
                }
            } else if leaf_tag == 0u {
                for (var i = 0u; i < count; i++) {
                    if intersect_sphere_t(ray, first + i, t_min, t_max) < MISS_T {
                        return true;
                    }
                }
            } else {
                for (var i = 0u; i < count; i++) {
                    let ref_val = prim_refs[first + i];
                    if ref_val.prim_type == 0u {
                        if intersect_sphere_t(ray, ref_val.prim_index, t_min, t_max) < MISS_T {
                            return true;
                        }
                    } else {
                        if intersect_triangle_tuv(ray, ref_val.prim_index, t_min, t_max).x < MISS_T {
                            return true;
                        }
                    }
                }
            }

            if stack_ptr == 0u {
                break;
            }
            stack_ptr -= 1u;
            cur_idx = stack[stack_ptr];
        } else {
            let left_idx = node.left_or_first;
            let right_idx = u32(node.right_or_neg_count);

            let hit_left = intersect_aabb_dist(ray.origin, inv_dir, bvh_nodes[left_idx].bbox_min, bvh_nodes[left_idx].bbox_max, t_min, t_max) < MISS_T;
            let hit_right = intersect_aabb_dist(ray.origin, inv_dir, bvh_nodes[right_idx].bbox_min, bvh_nodes[right_idx].bbox_max, t_min, t_max) < MISS_T;

            if hit_left && hit_right {
                cur_idx = left_idx;
                if stack_ptr < BVH_STACK_SIZE {
                    stack[stack_ptr] = right_idx;
                    stack_ptr += 1u;
                }
            } else if hit_left {
                cur_idx = left_idx;
            } else if hit_right {
                cur_idx = right_idx;
            } else {
                if stack_ptr == 0u {
                    break;
                }
                stack_ptr -= 1u;
                cur_idx = stack[stack_ptr];
            }
        }
    }

    return false;
}

fn evaluate_texture(mat: Material, point: vec3f) -> vec3f {
    if mat.texture_type == TEX_SOLID {
        return mat.albedo;
    }
    let scale = mat.checker_scale;
    let sx = i32(floor(point.x * scale));
    let sy = i32(floor(point.y * scale));
    let sz = i32(floor(point.z * scale));
    if (sx + sy + sz) % 2 == 0 {
        return mat.albedo;
    }
    return mat.checker_color_b;
}

fn sample_environment(direction: vec3f) -> vec3f {
    let dir = normalize(direction);
    if uniforms.has_env_map == 0u {
        let h = clamp(dir.y, 0.0, 1.0);
        let t = pow(h, 0.5);
        let horizon = vec3f(1.20, 1.30, 1.42);
        let zenith = vec3f(0.42, 0.70, 1.22);
        let sky = mix(horizon, zenith, t);
        let sun_dir = normalize(vec3f(0.35, 0.75, 0.55));
        let sun_glow = pow(max(dot(dir, sun_dir), 0.0), 6.0);
        return sky + vec3f(0.35, 0.28, 0.16) * sun_glow;
    }
    let theta = acos(clamp(dir.y, -1.0, 1.0));
    let phi = atan2(dir.z, dir.x) + uniforms.env_rotation;
    let u = fract((phi + PI) / TWO_PI);
    let v = theta / PI;
    return textureSampleLevel(env_map, env_sampler, vec2f(u, v), 0.0).xyz;
}

fn env_importance_pdf(direction: vec3f) -> f32 {
    let dir = normalize(direction);
    let theta = acos(clamp(dir.y, -1.0, 1.0));
    let phi = atan2(dir.z, dir.x) + uniforms.env_rotation;
    let u = fract((phi + PI) / TWO_PI);
    let v = clamp(theta / PI, 0.0, 1.0);

    let w = uniforms.env_map_size.x;
    let h = uniforms.env_map_size.y;
    let x = min(u32(u * f32(w)), w - 1u);
    let y = min(u32(v * f32(h)), h - 1u);
    let idx = y * w + x;

    let sin_theta = max(sin(theta), 1e-6);
    let pmf = env_alias[idx].pmf;
    return pmf * f32(w * h) / (2.0 * PI * PI * sin_theta);
}

fn sphere_one_minus_cos_max(dist_sq: f32, radius: f32) -> f32 {
    let sin2_max = (radius * radius) / dist_sq;
    if sin2_max >= 1.0 {
        return 1.0;
    }
    if sin2_max < 1e-4 {
        return 0.5 * sin2_max + 0.125 * sin2_max * sin2_max;
    }
    return 1.0 - sqrt(1.0 - sin2_max);
}

fn sphere_solid_angle_pdf(origin: vec3f, center: vec3f, radius: f32) -> f32 {
    let to_center = center - origin;
    let dist_sq = dot(to_center, to_center);
    if dist_sq <= radius * radius {
        return 0.0;
    }
    let one_minus_cos = sphere_one_minus_cos_max(dist_sq, radius);
    return 1.0 / max(TWO_PI * one_minus_cos, 1e-12);
}

fn eval_brdf_and_pdf(mat: Material, ray_in: Ray, hit: HitRecord, out_dir: vec3f) -> BrdfEval {
    var out: BrdfEval;
    out.brdf_cos = vec3f(0.0);
    out.pdf = 0.0;

    let ndotl = dot(hit.normal, out_dir);
    if ndotl <= 1e-5 {
        return out;
    }

    if mat.material_type == MAT_DIFFUSE {
        let color = evaluate_texture(mat, hit.point);
        let pdf = ndotl / PI;
        out.brdf_cos = color * pdf;
        out.pdf = pdf;
        return out;
    }

    if mat.material_type == MAT_GLOSSY {
        let v = -ray_in.direction;
        let ndotv = dot(hit.normal, v);
        if ndotv <= 1e-4 {
            return out;
        }
        let h = normalize(v + out_dir);
        let ndoth = max(dot(hit.normal, h), 0.0);
        let vdoth = max(dot(v, h), 0.0);
        if ndoth <= 0.0 {
            return out;
        }

        let alpha = ggx_alpha(mat.roughness);
        let d = ggx_ndf(ndoth, alpha);
        let lv = smith_lambda(ndotv, alpha);
        let ll = smith_lambda(ndotl, alpha);
        let g1_v = 1.0 / (1.0 + lv);
        let g2 = 1.0 / (1.0 + lv + ll);
        let color = evaluate_texture(mat, hit.point);
        let f = fresnel_schlick_metal(color, vdoth);

        let inv_4ndotv = 1.0 / (4.0 * ndotv);
        out.brdf_cos = f * (g2 * d * inv_4ndotv);
        out.pdf = g1_v * d * inv_4ndotv;
        return out;
    }

    return out;
}

fn schlick(cosine: f32, refraction_ratio: f32) -> f32 {
    var r0 = (1.0 - refraction_ratio) / (1.0 + refraction_ratio);
    r0 = r0 * r0;
    return r0 + (1.0 - r0) * pow(1.0 - cosine, 5.0);
}

fn refract_snell(uv: vec3f, n: vec3f, etai_over_etat: f32) -> vec3f {
    let cos_theta = min(dot(-uv, n), 1.0);
    let r_out_perp = (uv + n * cos_theta) * etai_over_etat;
    let r_out_parallel = n * -sqrt(abs(1.0 - dot(r_out_perp, r_out_perp)));
    return r_out_perp + r_out_parallel;
}

fn scatter_dielectric(mat: Material, ray: Ray, hit: HitRecord) -> ScatterResult {
    var result: ScatterResult;
    let unit_dir = ray.direction;
    let ior = mat.ior;
    let tint = mat.albedo;

    let refraction_ratio = select(ior, 1.0 / ior, hit.front_face);
    let cos_theta = min(dot(-unit_dir, hit.normal), 1.0);
    let sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));

    let cannot_refract = refraction_ratio * sin_theta > 1.0;
    let reflectance = schlick(cos_theta, refraction_ratio);

    var direction: vec3f;
    if cannot_refract || reflectance > rand() {
        direction = reflect(unit_dir, hit.normal);
    } else {
        direction = refract_snell(unit_dir, hit.normal, refraction_ratio);
    }
    direction = normalize(direction);

    let bias = select(-hit.normal, hit.normal, dot(direction, hit.normal) > 0.0) * RAY_ORIGIN_BIAS;

    result.ray = Ray(hit.point + bias, direction);
    result.attenuation = tint;
    result.pdf = 1.0;
    result.is_delta = true;
    result.scattered = true;
    return result;
}

fn scatter(mat: Material, ray: Ray, hit: HitRecord) -> ScatterResult {
    var result: ScatterResult;
    result.scattered = false;
    result.is_delta = true;
    result.pdf = 1.0;

    switch mat.material_type {
        case MAT_DIFFUSE: {
            let dir = sample_cosine_hemisphere(hit.normal);
            let ndotl = max(dot(hit.normal, dir), 1e-6);
            result.ray = Ray(hit.point + hit.normal * RAY_ORIGIN_BIAS, dir);
            result.attenuation = evaluate_texture(mat, hit.point);
            result.pdf = ndotl / PI;
            result.is_delta = false;
            result.scattered = true;
        }
        case MAT_SPECULAR: {
            let reflected = normalize(reflect(ray.direction, hit.normal));
            if dot(reflected, hit.normal) > 0.0 {
                result.ray = Ray(hit.point + hit.normal * RAY_ORIGIN_BIAS, reflected);
                result.attenuation = evaluate_texture(mat, hit.point);
                result.pdf = 1.0;
                result.is_delta = true;
                result.scattered = true;
            }
        }
        case MAT_GLOSSY: {
            let v = -ray.direction;
            let ndotv = dot(hit.normal, v);
            if ndotv > 1e-4 {
                let alpha = ggx_alpha(mat.roughness);
                let onb = make_onb(hit.normal);
                let ve = transpose(onb) * v;
                let h_local = sample_ggx_vndf(ve, alpha);
                let h = normalize(onb * h_local);
                let l = normalize(reflect(-v, h));
                let ndotl = dot(hit.normal, l);
                if ndotl > 1e-4 {
                    let ndoth = max(dot(hit.normal, h), 0.0);
                    let vdoth = max(dot(v, h), 0.0);
                    let base_color = evaluate_texture(mat, hit.point);
                    let f = fresnel_schlick_metal(base_color, vdoth);
                    let lv = smith_lambda(ndotv, alpha);
                    let ll = smith_lambda(ndotl, alpha);
                    let g1_v = 1.0 / (1.0 + lv);
                    let weight_g = (1.0 + lv) / (1.0 + lv + ll);
                    let d = ggx_ndf(ndoth, alpha);

                    result.ray = Ray(hit.point + hit.normal * RAY_ORIGIN_BIAS, l);
                    result.attenuation = f * weight_g;
                    result.pdf = g1_v * d / (4.0 * ndotv);
                    result.is_delta = false;
                    result.scattered = true;
                }
            }
        }
        case MAT_EMISSIVE: {
        }
        case MAT_DIELECTRIC: {
            result = scatter_dielectric(mat, ray, hit);
        }
        default: {
        }
    }

    return result;
}

fn trace_path(initial_ray: Ray) -> vec3f {
    var current_ray = initial_ray;
    var accumulated_light = vec3f(0.0);
    var throughput = vec3f(1.0);
    var prev_was_delta = true;
    var prev_bsdf_pdf = 1.0;
    var prev_origin = initial_ray.origin;

    let has_lights = uniforms.light_count > 0u;
    let has_env = uniforms.has_env_map == 1u;
    let p_pick_light = select(select(0.0, 1.0, has_lights), 0.25, has_lights && has_env);
    let p_pick_env = select(select(0.0, 1.0, has_env), 0.75, has_lights && has_env);

    for (var bounce = 0u; bounce <= uniforms.max_bounces; bounce++) {
        let hit = traverse_bvh(current_ray, SHADOW_EPSILON, MISS_T);

        if !hit.hit {
            let env_color = sample_environment(current_ray.direction);
            var mis_weight = 1.0;
            if !prev_was_delta && has_env {
                let env_pdf = p_pick_env * env_importance_pdf(current_ray.direction);
                mis_weight = power_heuristic(prev_bsdf_pdf, env_pdf);
            }
            accumulated_light += throughput * env_color * mis_weight;
            break;
        }

        let mat = materials[hit.material_index];

        if mat.material_type == MAT_EMISSIVE {
            let emit = mat.emission * mat.emission_intensity;
            var mis_weight = 1.0;
            if !prev_was_delta && hit.prim_type == 0u && has_lights {
                for (var li = 0u; li < uniforms.light_count; li++) {
                    if uniforms.lights[li].sphere_index == hit.prim_index {
                        let cr = uniforms.lights[li].center_radius;
                        let light_pdf = p_pick_light * sphere_solid_angle_pdf(prev_origin, cr.xyz, cr.w) / f32(uniforms.light_count);
                        mis_weight = power_heuristic(prev_bsdf_pdf, light_pdf);
                        break;
                    }
                }
            }
            accumulated_light += throughput * emit * mis_weight;
            break;
        }

        if (mat.material_type == MAT_DIFFUSE || mat.material_type == MAT_GLOSSY) && (has_lights || has_env) {
            let shadow_origin = hit.point + hit.normal * RAY_ORIGIN_BIAS;
            let sample_light = has_lights && (!has_env || rand() < p_pick_light);

            if sample_light {
                let li = min(u32(rand() * f32(uniforms.light_count)), uniforms.light_count - 1u);
                let light = uniforms.lights[li];
                let to_center = light.center_radius.xyz - shadow_origin;
                let dist_sq = dot(to_center, to_center);
                let radius = light.center_radius.w;
                let r_sq = radius * radius;

                if dist_sq > r_sq {
                    let one_minus_cos = sphere_one_minus_cos_max(dist_sq, radius);
                    let cone_pdf = 1.0 / max(TWO_PI * one_minus_cos, 1e-12);
                    let r1 = rand();
                    let r2 = rand();
                    let cos_theta = 1.0 - r1 * one_minus_cos;
                    let sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));
                    let phi = TWO_PI * r2;
                    let w_dir = to_center / sqrt(dist_sq);
                    let light_dir = normalize(make_onb(w_dir) * vec3f(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta));

                    let proj = dot(to_center, light_dir);
                    let disc = proj * proj - (dist_sq - r_sq);
                    if disc >= 0.0 {
                        let t_light = proj - sqrt(disc);
                        if t_light > 2.0 * SHADOW_EPSILON && dot(hit.normal, light_dir) > 1e-5 {
                            let eval = eval_brdf_and_pdf(mat, current_ray, hit, light_dir);
                            let light_pdf = p_pick_light * cone_pdf / f32(uniforms.light_count);
                            if eval.pdf > 0.0 && light_pdf > 0.0 {
                                let shadow_ray = Ray(shadow_origin, light_dir);
                                if !traverse_bvh_shadow(shadow_ray, SHADOW_EPSILON, t_light - 2.0 * SHADOW_EPSILON) {
                                    let mis = power_heuristic(light_pdf, eval.pdf);
                                    accumulated_light += throughput * eval.brdf_cos * light.emission * (mis / light_pdf);
                                }
                            }
                        }
                    }
                }
            } else {
                let w = uniforms.env_map_size.x;
                let h = uniforms.env_map_size.y;
                let n = w * h;
                let col = min(u32(rand() * f32(n)), n - 1u);
                let coin = rand();
                let entry = env_alias[col];
                let idx = select(entry.alias_idx, col, coin < entry.accept_prob);

                let tx = idx % w;
                let ty = idx / w;
                let u = (f32(tx) + rand()) / f32(w);
                let v = (f32(ty) + rand()) / f32(h);

                let theta = v * PI;
                let phi = u * TWO_PI - PI - uniforms.env_rotation;
                let sin_theta = sin(theta);
                let env_dir = vec3f(sin_theta * cos(phi), cos(theta), sin_theta * sin(phi));

                if dot(hit.normal, env_dir) > 1e-5 {
                    let env_pdf = p_pick_env * env_alias[idx].pmf * f32(n) / (2.0 * PI * PI * max(sin_theta, 1e-6));
                    let eval = eval_brdf_and_pdf(mat, current_ray, hit, env_dir);
                    if eval.pdf > 0.0 && env_pdf > 0.0 {
                        let shadow_ray = Ray(shadow_origin, env_dir);
                        if !traverse_bvh_shadow(shadow_ray, SHADOW_EPSILON, MISS_T) {
                            let env_rad = textureSampleLevel(env_map, env_sampler, vec2f(u, v), 0.0).xyz;
                            let mis = power_heuristic(env_pdf, eval.pdf);
                            accumulated_light += throughput * eval.brdf_cos * env_rad * (mis / env_pdf);
                        }
                    }
                }
            }
        }

        let scat = scatter(mat, current_ray, hit);
        if !scat.scattered {
            break;
        }

        throughput *= scat.attenuation;
        prev_was_delta = scat.is_delta;
        prev_bsdf_pdf = scat.pdf;
        prev_origin = scat.ray.origin;

        if bounce >= MIN_BOUNCES_BEFORE_RR {
            let survival = clamp(max(throughput.x, max(throughput.y, throughput.z)), 0.05, 0.95);
            if rand() > survival {
                break;
            }
            throughput /= survival;
        }

        current_ray = scat.ray;
    }

    return accumulated_light;
}

fn tonemap_aces(color: vec3f, exposure: f32) -> vec3f {
    let x = max(color * exposure * 0.6, vec3f(0.0));
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3f(0.0), vec3f(1.0));
}

fn tonemap_reinhard(color: vec3f, exposure: f32) -> vec3f {
    let exposed = max(color * exposure, vec3f(0.0));
    return exposed / (exposed + vec3f(1.0));
}

fn apply_tonemap(color: vec3f) -> vec3f {
    if uniforms.tonemapper == TONEMAP_ACES {
        return tonemap_aces(color, uniforms.exposure);
    }
    return tonemap_reinhard(color, uniforms.exposure);
}

fn linear_to_srgb(c: vec3f) -> vec3f {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3f(1.0 / 2.4)) - vec3f(0.055);
    return select(high, low, c <= vec3f(0.0031308));
}

fn write_display_pixel(pixel: vec2u, linear_avg: vec3f) {
    let tonemapped = apply_tonemap(linear_avg);
    let srgb = linear_to_srgb(clamp(tonemapped, vec3f(0.0), vec3f(1.0)));
    textureStore(output_texture, pixel, vec4f(srgb, 1.0));
}

@compute @workgroup_size(8, 8, 1)
fn trace_main(@builtin(global_invocation_id) global_id: vec3u) {
    let pixel = global_id.xy;
    if pixel.x >= uniforms.image_size.x || pixel.y >= uniforms.image_size.y {
        return;
    }

    let pixel_index = pixel.y * uniforms.image_size.x + pixel.x;
    var batch_sum = vec3f(0.0);

    for (var s = 0u; s < uniforms.samples_per_dispatch; s++) {
        let sample_idx = uniforms.sample_index + s;
        rng_state = pcg_hash(pixel_index ^ pcg_hash(sample_idx * 1000000007u + 1u));
        rng_state = pcg_hash(rng_state);

        let ray = generate_ray(pixel);
        let color = trace_path(ray);
        let safe_color = select(vec3f(0.0), color, color >= vec3f(0.0) && color < vec3f(1e20));
        batch_sum += min(safe_color, vec3f(FIREFLY_CLAMP));
    }

    let prev = accumulation[pixel_index].xyz;
    let new_acc = prev + batch_sum;
    accumulation[pixel_index] = vec4f(new_acc, 1.0);

    let total_samples = f32(uniforms.sample_index + uniforms.samples_per_dispatch);
    write_display_pixel(pixel, new_acc / total_samples);
}

@compute @workgroup_size(8, 8, 1)
fn tonemap_main(@builtin(global_invocation_id) global_id: vec3u) {
    let pixel = global_id.xy;
    if pixel.x >= uniforms.image_size.x || pixel.y >= uniforms.image_size.y {
        return;
    }

    let pixel_index = pixel.y * uniforms.image_size.x + pixel.x;
    let total_samples = f32(max(uniforms.total_samples, 1u));
    let averaged = accumulation[pixel_index].xyz / total_samples;
    write_display_pixel(pixel, averaged);
}
