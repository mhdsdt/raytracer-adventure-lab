#include <metal_stdlib>
#include <metal_raytracing>
#include <metal_simdgroup>

using namespace metal;
using namespace metal::raytracing;

constant bool FC_HAS_TRIS          [[function_constant(0)]];
constant bool FC_HAS_GRID          [[function_constant(1)]];
constant bool FC_GRID_2D           [[function_constant(2)]];
constant bool FC_GRID_HAS_TRIS     [[function_constant(3)]];
constant uint FC_GIANT_SPHERES     [[function_constant(4)]];
constant uint FC_DIRECT_QUADS      [[function_constant(5)]];
constant bool FC_HAS_ENV_MAP       [[function_constant(6)]];
constant uint FC_LIGHT_COUNT       [[function_constant(7)]];
constant bool FC_HAS_DOF           [[function_constant(8)]];
constant bool FC_HAS_CHECKER       [[function_constant(9)]];
constant bool FC_HAS_DIELECTRIC    [[function_constant(10)]];
constant bool FC_HAS_GLOSSY        [[function_constant(11)]];
constant bool FC_HAS_SPECULAR      [[function_constant(12)]];
constant uint FC_MAX_BOUNCES       [[function_constant(13)]];
constant uint FC_DIRECT_TRIS       [[function_constant(14)]];
constant bool FC_GIANT_OPAQUE      [[function_constant(15)]];

constant float PI = 3.14159265358979323846f;
constant float TWO_PI = 6.28318530717958647692f;
constant float INV_PI = 0.31830988618379067154f;
constant float INV_TWO_PI = 0.15915494309189533577f;
constant float SHADOW_EPSILON = 0.001f;
constant float RAY_ORIGIN_BIAS = 1e-4f;
constant float FIREFLY_CLAMP = 20.0f;
constant float SHADOW_CULL_EPS = 1e-4f;
// Start RR one bounce earlier than CPU/WGSL (still unbiased) to trim long tail paths.
constant uint MIN_BOUNCES_BEFORE_RR = 1u;
constant uint POOL_REFILL_MAX_ACTIVE = 24u;
constant float MIN_GGX_ALPHA = 0.0025f;
constant float MISS_T = 1e30f;

constant float R2_A = 0.7548776662466927f;
constant float R2_B = 0.5698402909980532f;

constant ushort MAT_DIFFUSE    = 0u;
constant ushort MAT_SPECULAR   = 1u;
constant ushort MAT_GLOSSY     = 2u;
constant ushort MAT_EMISSIVE   = 3u;
constant ushort MAT_DIELECTRIC = 4u;

constant ushort TEX_SOLID      = 0u;
constant uint TONEMAP_ACES     = 0u;

struct MetalLight {
    float4 center_radius;
    packed_float3 emission;
    uint sphere_index;
};

struct MetalSphereQuad {
    float4 cx;
    float4 cy;
    float4 cz;
    float4 r_sq;
};

struct MetalDirectTri {
    packed_float3 v0;
    uint material_index;
    packed_float3 e1;
    float _p1;
    packed_float3 e2;
    float _p2;
    packed_float3 normal;
    float _p3;
};

struct MetalUniforms {
    float4 cam_pos;
    float4 cam_lower_left;
    float4 cam_horizontal;
    float4 cam_vertical;
    float4 cam_forward;
    float4 cam_right;
    float4 cam_up;
    float4 tri_bounds_min;
    float4 tri_bounds_max;
    float4 grid_min;
    float4 grid_max;
    float4 grid_cell_sz;
    float4 grid_inv_cell;
    uint4  grid_dims;
    uint2  image_size;
    uint   sample_index;
    uint   samples_per_dispatch;
    uint   total_samples;
    uint   tonemapper;
    uint2  alias_size;
    float  aperture_radius;
    float  focus_distance;
    float  exposure;
    float  env_rot_cos;
    float  env_rot_sin;
    uint   _pad0;
    uint   _pad1;
    uint   _pad2;
    MetalLight lights[16];
    float4 giant_spheres[4];
    MetalSphereQuad direct_quads[4];
    MetalDirectTri direct_tris[8];
};

struct MetalSphereShade {
    packed_float3 center;
    float inv_radius;
    uint material_index;
    uint _pad;
};

struct MetalTriShading {
    packed_half3 n0;
    ushort material_index;
    packed_half3 n1;
    ushort has_normals;
    packed_half3 n2;
    ushort _pad;
};

struct MetalMaterial {
    half4 albedo_roughness;
    half4 emission_ior;
    half4 checker_scale;
    ushort4 meta;
};

struct MetalEnvAlias {
    ushort accept_prob_u16;
    ushort alias_idx;
    half pmf_scaled;
    half alias_pmf_scaled;
};

inline uint pcg_hash(uint input) {
    uint state = input * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

inline float rand_f(thread uint& state) {
    state ^= state << 13u;
    state ^= state >> 17u;
    state ^= state << 5u;
    return float(state) * 2.3283064365386963e-10f;
}

inline float max3(float3 v) {
    return max(v.x, max(v.y, v.z));
}

inline half pow5h(half x) {
    half x2 = x * x;
    return x2 * x2 * x;
}

inline half pow6h(half x) {
    half x2 = x * x;
    return x2 * x2 * x2;
}

inline half3x3 make_onb_h(half3 n) {
    half s = (n.z < 0.0h) ? -1.0h : 1.0h;
    half a = -1.0h / (s + n.z);
    half b = n.x * n.y * a;
    half3 t = half3(1.0h + s * n.x * n.x * a, s * b, -s * n.x);
    half3 bit = half3(b, s + n.y * n.y * a, -n.y);
    return half3x3(t, bit, n);
}

inline float3x3 make_onb_f(float3 n) {
    float s = (n.z < 0.0f) ? -1.0f : 1.0f;
    float a = -1.0f / (s + n.z);
    float b = n.x * n.y * a;
    float3 t = float3(1.0f + s * n.x * n.x * a, s * b, -s * n.x);
    float3 bit = float3(b, s + n.y * n.y * a, -n.y);
    return float3x3(t, bit, n);
}

inline float3 sample_cosine_hemisphere(half3 normal, thread uint& rng, thread float& out_ndotl) {
    half z = half(2.0f * rand_f(rng) - 1.0f);
    half r = sqrt(max(0.0h, 1.0h - z * z));
    half phi = half(TWO_PI * rand_f(rng));
    half c;
    half s = sincos(phi, c);
    half3 d = normal + half3(r * c, r * s, z);
    float3 df = float3(d);
    float len_sq = dot(df, df);
    if (len_sq > 1e-8f) {
        float inv_len = rsqrt(len_sq);
        out_ndotl = max(0.5f * len_sq * inv_len, 1e-6f);
        return df * inv_len;
    }
    out_ndotl = 1.0f;
    return float3(normal);
}

inline float power_heuristic(float pdf_a, float pdf_b) {
    float a2 = pdf_a * pdf_a;
    float b2 = pdf_b * pdf_b;
    float denom = a2 + b2;
    return (denom > 0.0f) ? (a2 / denom) : 0.0f;
}

inline float ggx_alpha(float roughness) {
    return max(roughness * roughness, MIN_GGX_ALPHA);
}

inline half3 fresnel_schlick_metal(half3 f0, half cos_theta) {
    half m = pow5h(clamp(1.0h - cos_theta, 0.0h, 1.0h));
    return mix(f0, half3(1.0h), m);
}

inline float smith_lambda(float ndotv, float alpha) {
    float nv = max(ndotv, 1e-4f);
    float a2 = alpha * alpha;
    float nv2 = nv * nv;
    return 0.5f * (sqrt(a2 + (1.0f - a2) * nv2) / nv - 1.0f);
}

inline float ggx_ndf(float ndoth, float alpha) {
    float a2 = alpha * alpha;
    float d = ndoth * ndoth * (a2 - 1.0f) + 1.0f;
    return a2 / max(PI * d * d, 1e-12f);
}

inline half3 sample_ggx_vndf(half3 ve, float alpha, thread uint& rng) {
    float3 vh = normalize(float3(alpha * float(ve.x), alpha * float(ve.y), float(ve.z)));
    float lensq = vh.x * vh.x + vh.y * vh.y;
    float3 t1 = (lensq > 0.0f) ? (float3(-vh.y, vh.x, 0.0f) * rsqrt(lensq)) : float3(1.0f, 0.0f, 0.0f);
    float3 t2 = cross(vh, t1);

    half r = sqrt(half(rand_f(rng)));
    half phi = half(TWO_PI * rand_f(rng));
    half cp;
    half sp = sincos(phi, cp);
    float t_1 = float(r * cp);
    float t_2 = float(r * sp);
    float s = 0.5f * (1.0f + vh.z);
    t_2 = (1.0f - s) * sqrt(max(0.0f, 1.0f - t_1 * t_1)) + s * t_2;

    float3 nh = t1 * t_1 + t2 * t_2 + vh * sqrt(max(0.0f, 1.0f - t_1 * t_1 - t_2 * t_2));
    return half3(normalize(float3(alpha * nh.x, alpha * nh.y, max(0.0f, nh.z))));
}

// Octahedral UV <-> direction and Y-rotation stay FP32 so narrow HDR sun disks never miss.
inline float3 rotate_y_fwd(float3 d, float c, float s) {
    return float3(fma(d.x, c, -d.z * s), d.y, fma(d.x, s, d.z * c));
}

inline float3 rotate_y_inv(float3 d, float c, float s) {
    return float3(fma(d.x, c, d.z * s), d.y, fma(-d.x, s, d.z * c));
}

inline float2 dir_to_oct_uv(float3 d, thread float& out_inv_l1) {
    float inv_l1 = 1.0f / (abs(d.x) + abs(d.y) + abs(d.z));
    out_inv_l1 = inv_l1;
    float2 p = d.xz * inv_l1;
    if (d.y < 0.0f) {
        float2 sgn = select(float2(-1.0f), float2(1.0f), p >= 0.0f);
        p = (1.0f - abs(p.yx)) * sgn;
    }
    return fma(p, 0.5f, 0.5f);
}

inline float3 oct_uv_to_dir(float2 uv, thread float& out_q_len) {
    float2 p = fma(uv, 2.0f, -1.0f);
    float y = 1.0f - abs(p.x) - abs(p.y);
    float t = max(-y, 0.0f);
    p += select(float2(t), float2(-t), p >= 0.0f);
    float3 q = float3(p.x, y, p.y);
    float len_sq = dot(q, q);
    float inv_len = rsqrt(len_sq);
    out_q_len = len_sq * inv_len;
    return q * inv_len;
}

inline half3 eval_procedural_sky_h(half3 dir) {
    half h = clamp(dir.y, 0.0h, 1.0h);
    half t = sqrt(h);
    half3 sky = mix(half3(1.20h, 1.30h, 1.42h), half3(0.42h, 0.70h, 1.22h), t);
    half3 sun_dir = half3(0.351979h, 0.754241h, 0.553110h);
    half sun_glow = pow6h(max(dot(dir, sun_dir), 0.0h));
    return sky + half3(0.35h, 0.28h, 0.16h) * sun_glow;
}

inline float env_oct_pdf(
    float3 rot_dir,
    constant MetalUniforms& u,
    device const MetalEnvAlias* env_alias
) {
    float inv_l1;
    float2 uv = dir_to_oct_uv(rot_dir, inv_l1);
    uint w = u.alias_size.x;
    uint h = u.alias_size.y;
    uint x = min(uint(uv.x * float(w)), w - 1u);
    uint y = min(uint(uv.y * float(h)), h - 1u);
    float pmf_scaled = float(env_alias[y * w + x].pmf_scaled);
    return pmf_scaled * (inv_l1 * inv_l1 * inv_l1);
}

inline half3 evaluate_texture(MetalMaterial mat, float3 point) {
    if (!FC_HAS_CHECKER || mat.meta.y == TEX_SOLID) {
        return mat.albedo_roughness.xyz;
    }
    float scale = float(mat.checker_scale.w);
    int sx = int(floor(point.x * scale));
    int sy = int(floor(point.y * scale));
    int sz = int(floor(point.z * scale));
    return (((sx + sy + sz) & 1) == 0) ? mat.albedo_roughness.xyz : mat.checker_scale.xyz;
}

inline float sphere_one_minus_cos_max(float dist_sq, float radius) {
    float sin2_max = (radius * radius) / dist_sq;
    if (sin2_max >= 1.0f) return 1.0f;
    if (sin2_max < 1e-4f) return 0.5f * sin2_max + 0.125f * sin2_max * sin2_max;
    return 1.0f - sqrt(1.0f - sin2_max);
}

inline float sphere_solid_angle_pdf(float3 origin, float3 center, float radius) {
    float3 to_center = center - origin;
    float dist_sq = dot(to_center, to_center);
    if (dist_sq <= radius * radius) return 0.0f;
    float one_minus_cos = sphere_one_minus_cos_max(dist_sq, radius);
    return INV_TWO_PI / max(one_minus_cos, 1e-12f);
}

inline void eval_brdf_and_pdf(
    ushort mat_type,
    half mat_roughness,
    half3 surf_color,
    half3 ray_dir,
    half3 hit_normal,
    half3 out_dir,
    float ndotl,
    thread float3& out_brdf_cos,
    thread float& out_pdf
) {
    if (mat_type == MAT_DIFFUSE) {
        float pdf = ndotl * INV_PI;
        out_brdf_cos = float3(surf_color) * pdf;
        out_pdf = pdf;
        return;
    }

    if (FC_HAS_GLOSSY && mat_type == MAT_GLOSSY) {
        half3 v = -ray_dir;
        float ndotv = float(dot(hit_normal, v));
        if (ndotv <= 1e-4f) {
            out_brdf_cos = float3(0.0f);
            out_pdf = 0.0f;
            return;
        }
        half3 h = normalize(v + out_dir);
        float ndoth = max(float(dot(hit_normal, h)), 0.0f);
        half vdoth = max(dot(v, h), 0.0h);
        if (ndoth <= 0.0f) {
            out_brdf_cos = float3(0.0f);
            out_pdf = 0.0f;
            return;
        }
        float alpha = ggx_alpha(float(mat_roughness));
        float d = ggx_ndf(ndoth, alpha);
        float lv = smith_lambda(ndotv, alpha);
        float ll = smith_lambda(ndotl, alpha);
        float g1_v = 1.0f / (1.0f + lv);
        float g2 = 1.0f / (1.0f + lv + ll);
        half3 f = fresnel_schlick_metal(surf_color, vdoth);
        float inv_4ndotv = 0.25f / ndotv;
        out_brdf_cos = float3(f) * (g2 * d * inv_4ndotv);
        out_pdf = g1_v * d * inv_4ndotv;
        return;
    }

    out_brdf_cos = float3(0.0f);
    out_pdf = 0.0f;
}

inline bool slab_hit_any(
    float3 bmin,
    float3 bmax,
    float3 inv_dir,
    float3 neg_orig_inv_dir,
    float t_min,
    float t_max
) {
    float3 t0 = fma(bmin, inv_dir, neg_orig_inv_dir);
    float3 t1 = fma(bmax, inv_dir, neg_orig_inv_dir);
    float3 tmin3 = min(t0, t1);
    float3 tmax3 = max(t0, t1);
    float t_near = max(max(tmin3.x, tmin3.y), max(tmin3.z, t_min));
    float t_far  = min(min(tmax3.x, tmax3.y), min(tmax3.z, t_max));
    return t_near <= t_far;
}

inline float intersect_sphere_precise_t(float4 s, float3 orig, float3 dir, float t_min, float t_max) {
    float3 oc = s.xyz - orig;
    float b = dot(oc, dir);
    if (FC_GIANT_OPAQUE && b <= 0.0f) return MISS_T;
    float3 qc = fma(-b, dir, oc);
    float disc = s.w - dot(qc, qc);
    if (disc >= 0.0f && (FC_GIANT_OPAQUE || b >= 0.0f || disc >= b * b)) {
        float sqrtd = sqrt(disc);
        float t = b - sqrtd;
        if (t >= t_min && t < t_max) return t;
        if (!FC_GIANT_OPAQUE) {
            t = b + sqrtd;
            if (t >= t_min && t < t_max) return t;
        }
    }
    return MISS_T;
}

inline bool intersect_sphere_precise_any(float4 s, float3 orig, float3 dir, float t_min, float t_max) {
    float3 oc = s.xyz - orig;
    float b = dot(oc, dir);
    if (FC_GIANT_OPAQUE && b <= 0.0f) return false;
    float3 qc = fma(-b, dir, oc);
    float disc = s.w - dot(qc, qc);
    if (disc >= 0.0f && (FC_GIANT_OPAQUE || b >= 0.0f || disc >= b * b)) {
        float sqrtd = sqrt(disc);
        float t = b - sqrtd;
        if (t >= t_min && t <= t_max) return true;
        if (!FC_GIANT_OPAQUE) {
            t = b + sqrtd;
            if (t >= t_min && t <= t_max) return true;
        }
    }
    return false;
}

inline float intersect_sphere_fast_t(float4 s, float3 orig, float3 dir, float t_min, float t_max) {
    float3 oc = s.xyz - orig;
    float b = dot(oc, dir);
    float c = dot(oc, oc) - s.w;
    if (b <= 0.0f && c > 0.0f) return MISS_T;
    float disc = fma(b, b, -c);
    if (disc >= 0.0f) {
        float sqrtd = sqrt(disc);
        float t = b - sqrtd;
        if (t >= t_min && t < t_max) return t;
        t = b + sqrtd;
        if (t >= t_min && t < t_max) return t;
    }
    return MISS_T;
}

inline bool intersect_sphere_fast_any(float4 s, float3 orig, float3 dir, float t_min, float t_max) {
    float3 oc = s.xyz - orig;
    float b = dot(oc, dir);
    float c = dot(oc, oc) - s.w;
    if (b <= 0.0f && c > 0.0f) return false;
    float disc = fma(b, b, -c);
    if (disc >= 0.0f) {
        float sqrtd = sqrt(disc);
        float t = b - sqrtd;
        if (t >= t_min && t <= t_max) return true;
        t = b + sqrtd;
        if (t >= t_min && t <= t_max) return true;
    }
    return false;
}

inline void intersect_sphere_quad_t(
    MetalSphereQuad q,
    uint base_idx,
    float3 orig,
    float3 dir,
    float t_min,
    thread float& best_t,
    thread uint& best_type,
    thread uint& best_idx,
    thread bool& best_hit
) {
    float4 ocx = q.cx - orig.x;
    float4 ocy = q.cy - orig.y;
    float4 ocz = q.cz - orig.z;
    float4 b = fma(ocx, dir.x, fma(ocy, dir.y, ocz * dir.z));
    float4 c = fma(ocx, ocx, fma(ocy, ocy, fma(ocz, ocz, -q.r_sq)));
    float4 disc = fma(b, b, -c);
    bool4 valid = (disc >= 0.0f) & ((b > 0.0f) | (c < 0.0f));
    if (any(valid)) {
        float4 sqrtd = sqrt(max(disc, 0.0f));
        float4 t1 = b - sqrtd;
        float4 t2 = b + sqrtd;
        float4 t = select(t2, t1, t1 >= t_min);
        t = select(float4(MISS_T), t, valid & (t >= t_min) & (t < best_t));
        float t01 = min(t.x, t.y);
        float t23 = min(t.z, t.w);
        float tmin = min(t01, t23);
        if (tmin < best_t) {
            uint lane = (t01 <= t23) ? ((t.x <= t.y) ? 0u : 1u) : ((t.z <= t.w) ? 2u : 3u);
            best_t = tmin;
            best_type = 0u;
            best_idx = base_idx + lane;
            best_hit = true;
        }
    }
}

inline bool intersect_sphere_quad_any(
    MetalSphereQuad q,
    float3 orig,
    float3 dir,
    float t_min,
    float t_max
) {
    float4 ocx = q.cx - orig.x;
    float4 ocy = q.cy - orig.y;
    float4 ocz = q.cz - orig.z;
    float4 b = fma(ocx, dir.x, fma(ocy, dir.y, ocz * dir.z));
    float4 c = fma(ocx, ocx, fma(ocy, ocy, fma(ocz, ocz, -q.r_sq)));
    float4 disc = fma(b, b, -c);
    bool4 valid = (disc >= 0.0f) & ((b > 0.0f) | (c < 0.0f));
    if (any(valid)) {
        float4 sqrtd = sqrt(max(disc, 0.0f));
        float4 t1 = b - sqrtd;
        float4 t2 = b + sqrtd;
        bool4 hit = valid & (((t1 >= t_min) & (t1 <= t_max)) | ((t2 >= t_min) & (t2 <= t_max)));
        return any(hit);
    }
    return false;
}

inline float intersect_direct_tri_t(MetalDirectTri tri, float3 orig, float3 dir, float t_min, float t_max) {
    float3 e1 = float3(tri.e1);
    float3 e2 = float3(tri.e2);
    float3 pvec = cross(dir, e2);
    float det = dot(e1, pvec);
    if (abs(det) < 1e-8f) return MISS_T;
    float inv_det = 1.0f / det;
    float3 tvec = orig - float3(tri.v0);
    float u = dot(tvec, pvec) * inv_det;
    if (u < 0.0f || u > 1.0f) return MISS_T;
    float3 qvec = cross(tvec, e1);
    float v = dot(dir, qvec) * inv_det;
    if (v < 0.0f || u + v > 1.0f) return MISS_T;
    float t = dot(e2, qvec) * inv_det;
    return (t >= t_min && t < t_max) ? t : MISS_T;
}

inline bool intersect_direct_tri_any(MetalDirectTri tri, float3 orig, float3 dir, float t_min, float t_max) {
    float3 e1 = float3(tri.e1);
    float3 e2 = float3(tri.e2);
    float3 pvec = cross(dir, e2);
    float det = dot(e1, pvec);
    if (abs(det) < 1e-8f) return false;
    float inv_det = 1.0f / det;
    float3 tvec = orig - float3(tri.v0);
    float u = dot(tvec, pvec) * inv_det;
    if (u < 0.0f || u > 1.0f) return false;
    float3 qvec = cross(tvec, e1);
    float v = dot(dir, qvec) * inv_det;
    if (v < 0.0f || u + v > 1.0f) return false;
    float t = dot(e2, qvec) * inv_det;
    return (t >= t_min && t <= t_max);
}

struct SceneHit {
    float t;
    uint prim_type;  // 0 = sphere, 1 = hw tri, 2 = direct tri, 3 = grid flat tri
    uint prim_index;
    float2 bary;
    bool hit;
};

// grid_cells[cell]: bits 0..15 = sph_offset, bits 16..23 = sph_count, bits 24..31 = tri_count.
inline void test_grid_cell_closest(
    uint cell_idx,
    uint grid_base,
    float3 orig,
    float3 dir,
    float t_min,
    device const float4* grid_cell_spheres,
    device const uint* grid_cells,
    device const ushort* grid_cell_ids,
    device const uint* grid_tri_cells,
    device const ushort* grid_tri_refs,
    device const MetalDirectTri* grid_tris,
    thread SceneHit& best
) {
    uint entry = grid_cells[cell_idx];
    if (entry == 0u) return;

    uint sph_cnt = (entry >> 16u) & 0xFFu;
    uint offset = entry & 0xFFFFu;
    for (uint k = 0u; k < sph_cnt; k++) {
        float t = intersect_sphere_fast_t(grid_cell_spheres[offset + k], orig, dir, t_min, best.t);
        if (t < best.t) {
            best.t = t;
            best.prim_type = 0u;
            best.prim_index = grid_base + uint(grid_cell_ids[offset + k]);
            best.hit = true;
        }
    }
    if (FC_GRID_HAS_TRIS && (entry >= 0x01000000u)) {
        uint t_entry = grid_tri_cells[cell_idx];
        uint t_cnt = t_entry >> 16u;
        uint t_off = t_entry & 0xFFFFu;
        for (uint k = 0u; k < t_cnt; k++) {
            uint ti = uint(grid_tri_refs[t_off + k]);
            float t = intersect_direct_tri_t(grid_tris[ti], orig, dir, t_min, best.t);
            if (t < best.t) {
                best.t = t;
                best.prim_type = 3u;
                best.prim_index = ti;
                best.hit = true;
            }
        }
    }
}

inline bool test_grid_cell_any(
    uint cell_idx,
    float3 orig,
    float3 dir,
    float t_min,
    float t_max,
    device const float4* grid_cell_spheres,
    device const uint* grid_cells,
    device const uint* grid_tri_cells,
    device const ushort* grid_tri_refs,
    device const MetalDirectTri* grid_tris
) {
    uint entry = grid_cells[cell_idx];
    if (entry == 0u) return false;

    uint sph_cnt = (entry >> 16u) & 0xFFu;
    uint offset = entry & 0xFFFFu;
    for (uint k = 0u; k < sph_cnt; k++) {
        if (intersect_sphere_fast_any(grid_cell_spheres[offset + k], orig, dir, t_min, t_max)) return true;
    }
    if (FC_GRID_HAS_TRIS && (entry >= 0x01000000u)) {
        uint t_entry = grid_tri_cells[cell_idx];
        uint t_cnt = t_entry >> 16u;
        uint t_off = t_entry & 0xFFFFu;
        for (uint k = 0u; k < t_cnt; k++) {
            if (intersect_direct_tri_any(grid_tris[uint(grid_tri_refs[t_off + k])], orig, dir, t_min, t_max)) return true;
        }
    }
    return false;
}

inline SceneHit intersect_scene(
    float3 orig,
    float3 dir,
    float t_min,
    float t_max,
    constant MetalUniforms& u,
    device const float4* grid_cell_spheres,
    device const uint* grid_cells,
    device const ushort* grid_cell_ids,
    device const uint* grid_tri_cells,
    device const ushort* grid_tri_refs,
    device const MetalDirectTri* grid_tris,
    primitive_acceleration_structure tri_accel
) {
    SceneHit best;
    best.t = t_max;
    best.prim_type = 0u;
    best.prim_index = 0u;
    best.bary = float2(0.0f);
    best.hit = false;

    if (FC_GIANT_SPHERES > 0u) {
        #pragma unroll
        for (uint i = 0u; i < FC_GIANT_SPHERES; i++) {
            float t = intersect_sphere_precise_t(u.giant_spheres[i], orig, dir, t_min, best.t);
            if (t < best.t) {
                best.t = t;
                best.prim_type = 0u;
                best.prim_index = i;
                best.hit = true;
            }
        }
    }

    if (FC_DIRECT_QUADS > 0u) {
        #pragma unroll
        for (uint q = 0u; q < FC_DIRECT_QUADS; q++) {
            intersect_sphere_quad_t(
                u.direct_quads[q],
                FC_GIANT_SPHERES + q * 4u,
                orig, dir, t_min,
                best.t, best.prim_type, best.prim_index, best.hit
            );
        }
    }

    if (FC_DIRECT_TRIS > 0u) {
        #pragma unroll
        for (uint i = 0u; i < FC_DIRECT_TRIS; i++) {
            float t = intersect_direct_tri_t(u.direct_tris[i], orig, dir, t_min, best.t);
            if (t < best.t) {
                best.t = t;
                best.prim_type = 2u;
                best.prim_index = i;
                best.hit = true;
            }
        }
    }

    float3 inv_dir = float3(0.0f);
    float3 neg_orig_inv_dir = float3(0.0f);
    if (FC_HAS_GRID || FC_HAS_TRIS) {
        inv_dir = 1.0f / select(dir, float3(1e-8f), abs(dir) < 1e-8f);
        neg_orig_inv_dir = -orig * inv_dir;
    }

    if (FC_HAS_GRID) {
        float3 gmin = u.grid_min.xyz;
        float3 gmax = u.grid_max.xyz;
        float3 t0 = fma(gmin, inv_dir, neg_orig_inv_dir);
        float3 t1 = fma(gmax, inv_dir, neg_orig_inv_dir);
        float3 tmin3 = min(t0, t1);
        float3 tmax3 = max(t0, t1);
        float t_enter = max(max(tmin3.x, tmin3.y), max(tmin3.z, t_min));
        float t_exit  = min(min(tmax3.x, tmax3.y), min(tmax3.z, best.t));

        if (t_enter <= t_exit) {
            uint nx = u.grid_dims.x;
            uint nz = u.grid_dims.z;
            float3 cell_sz = u.grid_cell_sz.xyz;
            float3 inv_cell = u.grid_inv_cell.xyz;
            float3 p = orig + dir * t_enter;
            const uint grid_base = FC_GIANT_SPHERES + FC_DIRECT_QUADS * 4u;

            if (FC_GRID_2D) {
                int ix = clamp(int(floor((p.x - gmin.x) * inv_cell.x)), 0, int(nx) - 1);
                int iz = clamp(int(floor((p.z - gmin.z) * inv_cell.z)), 0, int(nz) - 1);
                int step_x = (dir.x >= 0.0f) ? 1 : -1;
                int step_z = (dir.z >= 0.0f) ? 1 : -1;
                float next_x = gmin.x + float(ix + ((step_x > 0) ? 1 : 0)) * cell_sz.x;
                float next_z = gmin.z + float(iz + ((step_z > 0) ? 1 : 0)) * cell_sz.z;
                float t_max_x = (abs(dir.x) > 1e-8f) ? ((next_x - orig.x) * inv_dir.x) : MISS_T;
                float t_max_z = (abs(dir.z) > 1e-8f) ? ((next_z - orig.z) * inv_dir.z) : MISS_T;
                float t_delta_x = (abs(dir.x) > 1e-8f) ? abs(cell_sz.x * inv_dir.x) : MISS_T;
                float t_delta_z = (abs(dir.z) > 1e-8f) ? abs(cell_sz.z * inv_dir.z) : MISS_T;

                while (true) {
                    test_grid_cell_closest(
                        uint(iz) * nx + uint(ix), grid_base, orig, dir, t_min,
                        grid_cell_spheres, grid_cells, grid_cell_ids,
                        grid_tri_cells, grid_tri_refs, grid_tris, best
                    );
                    if (t_max_x <= t_max_z) {
                        if (t_max_x >= best.t || t_max_x > t_exit) break;
                        ix += step_x;
                        if (ix < 0 || ix >= int(nx)) break;
                        t_max_x += t_delta_x;
                    } else {
                        if (t_max_z >= best.t || t_max_z > t_exit) break;
                        iz += step_z;
                        if (iz < 0 || iz >= int(nz)) break;
                        t_max_z += t_delta_z;
                    }
                }
            } else {
                uint ny = u.grid_dims.y;
                float3 gp = (p - gmin) * inv_cell;
                int ix = clamp(int(floor(gp.x)), 0, int(nx) - 1);
                int iy = clamp(int(floor(gp.y)), 0, int(ny) - 1);
                int iz = clamp(int(floor(gp.z)), 0, int(nz) - 1);
                int step_x = (dir.x >= 0.0f) ? 1 : -1;
                int step_y = (dir.y >= 0.0f) ? 1 : -1;
                int step_z = (dir.z >= 0.0f) ? 1 : -1;
                float next_x = gmin.x + float(ix + ((step_x > 0) ? 1 : 0)) * cell_sz.x;
                float next_y = gmin.y + float(iy + ((step_y > 0) ? 1 : 0)) * cell_sz.y;
                float next_z = gmin.z + float(iz + ((step_z > 0) ? 1 : 0)) * cell_sz.z;
                float t_max_x = (abs(dir.x) > 1e-8f) ? ((next_x - orig.x) * inv_dir.x) : MISS_T;
                float t_max_y = (abs(dir.y) > 1e-8f) ? ((next_y - orig.y) * inv_dir.y) : MISS_T;
                float t_max_z = (abs(dir.z) > 1e-8f) ? ((next_z - orig.z) * inv_dir.z) : MISS_T;
                float t_delta_x = (abs(dir.x) > 1e-8f) ? abs(cell_sz.x * inv_dir.x) : MISS_T;
                float t_delta_y = (abs(dir.y) > 1e-8f) ? abs(cell_sz.y * inv_dir.y) : MISS_T;
                float t_delta_z = (abs(dir.z) > 1e-8f) ? abs(cell_sz.z * inv_dir.z) : MISS_T;

                while (true) {
                    test_grid_cell_closest(
                        (uint(iy) * nz + uint(iz)) * nx + uint(ix), grid_base, orig, dir, t_min,
                        grid_cell_spheres, grid_cells, grid_cell_ids,
                        grid_tri_cells, grid_tri_refs, grid_tris, best
                    );
                    if (t_max_x <= t_max_y && t_max_x <= t_max_z) {
                        if (t_max_x >= best.t || t_max_x > t_exit) break;
                        ix += step_x;
                        if (ix < 0 || ix >= int(nx)) break;
                        t_max_x += t_delta_x;
                    } else if (t_max_y <= t_max_z) {
                        if (t_max_y >= best.t || t_max_y > t_exit) break;
                        iy += step_y;
                        if (iy < 0 || iy >= int(ny)) break;
                        t_max_y += t_delta_y;
                    } else {
                        if (t_max_z >= best.t || t_max_z > t_exit) break;
                        iz += step_z;
                        if (iz < 0 || iz >= int(nz)) break;
                        t_max_z += t_delta_z;
                    }
                }
            }
        }
    }

    if (FC_HAS_TRIS) {
        if (slab_hit_any(u.tri_bounds_min.xyz, u.tri_bounds_max.xyz, inv_dir, neg_orig_inv_dir, t_min, best.t)) {
            ray r;
            r.origin = orig;
            r.direction = dir;
            r.min_distance = t_min;
            r.max_distance = best.t;

            intersector<triangle_data> inter;
            inter.assume_geometry_type(geometry_type::triangle);
            inter.force_opacity(forced_opacity::opaque);
            inter.accept_any_intersection(false);

            auto res = inter.intersect(r, tri_accel);
            if (res.type == intersection_type::triangle) {
                best.t = res.distance;
                best.prim_type = 1u;
                best.prim_index = res.primitive_id;
                best.bary = res.triangle_barycentric_coord;
                best.hit = true;
            }
        }
    }

    return best;
}

inline bool intersect_shadow(
    float3 orig,
    float3 dir,
    float t_min,
    float t_max,
    constant MetalUniforms& u,
    device const float4* grid_cell_spheres,
    device const uint* grid_cells,
    device const uint* grid_tri_cells,
    device const ushort* grid_tri_refs,
    device const MetalDirectTri* grid_tris,
    primitive_acceleration_structure tri_accel
) {
    if (t_max <= t_min) return false;

    if (FC_GIANT_SPHERES > 0u) {
        #pragma unroll
        for (uint i = 0u; i < FC_GIANT_SPHERES; i++) {
            if (intersect_sphere_precise_any(u.giant_spheres[i], orig, dir, t_min, t_max)) {
                return true;
            }
        }
    }

    if (FC_DIRECT_QUADS > 0u) {
        #pragma unroll
        for (uint q = 0u; q < FC_DIRECT_QUADS; q++) {
            if (intersect_sphere_quad_any(u.direct_quads[q], orig, dir, t_min, t_max)) {
                return true;
            }
        }
    }

    if (FC_DIRECT_TRIS > 0u) {
        #pragma unroll
        for (uint i = 0u; i < FC_DIRECT_TRIS; i++) {
            if (intersect_direct_tri_any(u.direct_tris[i], orig, dir, t_min, t_max)) {
                return true;
            }
        }
    }

    float3 inv_dir = float3(0.0f);
    float3 neg_orig_inv_dir = float3(0.0f);
    if (FC_HAS_GRID || FC_HAS_TRIS) {
        inv_dir = 1.0f / select(dir, float3(1e-8f), abs(dir) < 1e-8f);
        neg_orig_inv_dir = -orig * inv_dir;
    }

    if (FC_HAS_GRID) {
        float3 gmin = u.grid_min.xyz;
        float3 gmax = u.grid_max.xyz;
        float3 t0 = fma(gmin, inv_dir, neg_orig_inv_dir);
        float3 t1 = fma(gmax, inv_dir, neg_orig_inv_dir);
        float3 tmin3 = min(t0, t1);
        float3 tmax3 = max(t0, t1);
        float t_enter = max(max(tmin3.x, tmin3.y), max(tmin3.z, t_min));
        float t_exit  = min(min(tmax3.x, tmax3.y), min(tmax3.z, t_max));

        if (t_enter <= t_exit) {
            uint nx = u.grid_dims.x;
            uint nz = u.grid_dims.z;
            float3 cell_sz = u.grid_cell_sz.xyz;
            float3 inv_cell = u.grid_inv_cell.xyz;
            float3 p = orig + dir * t_enter;

            if (FC_GRID_2D) {
                int ix = clamp(int(floor((p.x - gmin.x) * inv_cell.x)), 0, int(nx) - 1);
                int iz = clamp(int(floor((p.z - gmin.z) * inv_cell.z)), 0, int(nz) - 1);
                int step_x = (dir.x >= 0.0f) ? 1 : -1;
                int step_z = (dir.z >= 0.0f) ? 1 : -1;
                float next_x = gmin.x + float(ix + ((step_x > 0) ? 1 : 0)) * cell_sz.x;
                float next_z = gmin.z + float(iz + ((step_z > 0) ? 1 : 0)) * cell_sz.z;
                float t_max_x = (abs(dir.x) > 1e-8f) ? ((next_x - orig.x) * inv_dir.x) : MISS_T;
                float t_max_z = (abs(dir.z) > 1e-8f) ? ((next_z - orig.z) * inv_dir.z) : MISS_T;
                float t_delta_x = (abs(dir.x) > 1e-8f) ? abs(cell_sz.x * inv_dir.x) : MISS_T;
                float t_delta_z = (abs(dir.z) > 1e-8f) ? abs(cell_sz.z * inv_dir.z) : MISS_T;

                while (true) {
                    if (test_grid_cell_any(
                        uint(iz) * nx + uint(ix), orig, dir, t_min, t_max,
                        grid_cell_spheres, grid_cells, grid_tri_cells, grid_tri_refs, grid_tris
                    )) return true;
                    if (t_max_x <= t_max_z) {
                        if (t_max_x > t_exit) break;
                        ix += step_x;
                        if (ix < 0 || ix >= int(nx)) break;
                        t_max_x += t_delta_x;
                    } else {
                        if (t_max_z > t_exit) break;
                        iz += step_z;
                        if (iz < 0 || iz >= int(nz)) break;
                        t_max_z += t_delta_z;
                    }
                }
            } else {
                uint ny = u.grid_dims.y;
                float3 gp = (p - gmin) * inv_cell;
                int ix = clamp(int(floor(gp.x)), 0, int(nx) - 1);
                int iy = clamp(int(floor(gp.y)), 0, int(ny) - 1);
                int iz = clamp(int(floor(gp.z)), 0, int(nz) - 1);
                int step_x = (dir.x >= 0.0f) ? 1 : -1;
                int step_y = (dir.y >= 0.0f) ? 1 : -1;
                int step_z = (dir.z >= 0.0f) ? 1 : -1;
                float next_x = gmin.x + float(ix + ((step_x > 0) ? 1 : 0)) * cell_sz.x;
                float next_y = gmin.y + float(iy + ((step_y > 0) ? 1 : 0)) * cell_sz.y;
                float next_z = gmin.z + float(iz + ((step_z > 0) ? 1 : 0)) * cell_sz.z;
                float t_max_x = (abs(dir.x) > 1e-8f) ? ((next_x - orig.x) * inv_dir.x) : MISS_T;
                float t_max_y = (abs(dir.y) > 1e-8f) ? ((next_y - orig.y) * inv_dir.y) : MISS_T;
                float t_max_z = (abs(dir.z) > 1e-8f) ? ((next_z - orig.z) * inv_dir.z) : MISS_T;
                float t_delta_x = (abs(dir.x) > 1e-8f) ? abs(cell_sz.x * inv_dir.x) : MISS_T;
                float t_delta_y = (abs(dir.y) > 1e-8f) ? abs(cell_sz.y * inv_dir.y) : MISS_T;
                float t_delta_z = (abs(dir.z) > 1e-8f) ? abs(cell_sz.z * inv_dir.z) : MISS_T;

                while (true) {
                    if (test_grid_cell_any(
                        (uint(iy) * nz + uint(iz)) * nx + uint(ix), orig, dir, t_min, t_max,
                        grid_cell_spheres, grid_cells, grid_tri_cells, grid_tri_refs, grid_tris
                    )) return true;
                    if (t_max_x <= t_max_y && t_max_x <= t_max_z) {
                        if (t_max_x > t_exit) break;
                        ix += step_x;
                        if (ix < 0 || ix >= int(nx)) break;
                        t_max_x += t_delta_x;
                    } else if (t_max_y <= t_max_z) {
                        if (t_max_y > t_exit) break;
                        iy += step_y;
                        if (iy < 0 || iy >= int(ny)) break;
                        t_max_y += t_delta_y;
                    } else {
                        if (t_max_z > t_exit) break;
                        iz += step_z;
                        if (iz < 0 || iz >= int(nz)) break;
                        t_max_z += t_delta_z;
                    }
                }
            }
        }
    }

    if (FC_HAS_TRIS) {
        if (slab_hit_any(u.tri_bounds_min.xyz, u.tri_bounds_max.xyz, inv_dir, neg_orig_inv_dir, t_min, t_max)) {
            ray r;
            r.origin = orig;
            r.direction = dir;
            r.min_distance = t_min;
            r.max_distance = t_max;

            intersector<> inter;
            inter.assume_geometry_type(geometry_type::triangle);
            inter.force_opacity(forced_opacity::opaque);
            inter.accept_any_intersection(true);

            auto res = inter.intersect(r, tri_accel);
            if (res.type != intersection_type::none) return true;
        }
    }

    return false;
}

struct PathState {
    float3 ray_orig;
    float3 ray_dir;
    half3 throughput;
    half3 path_rad;
    half prev_bsdf_pdf;
    ushort bounce_flags; // bits 0..7 = bounce, bit 8 = prev_was_delta, bits 9..10 = wave_phase
    uint rng;
};

struct PixelContext {
    uint pixel_index;
    float3 pixel_base;
    float2 cp_shift;
};

inline PixelContext make_pixel_context(uint2 pixel, constant MetalUniforms& u) {
    uint pixel_index = pixel.y * u.image_size.x + pixel.x;
    float3 pixel_base = u.cam_lower_left.xyz
        + u.cam_horizontal.xyz * float(pixel.x)
        + u.cam_vertical.xyz * float(pixel.y);
    uint cp_h1 = pcg_hash(pixel_index * 747796405u + 1337u);
    uint cp_h2 = pcg_hash(cp_h1);
    float2 cp_shift = float2(
        float(cp_h1) * 2.3283064365386963e-10f,
        float(cp_h2) * 2.3283064365386963e-10f
    );
    return { pixel_index, pixel_base, cp_shift };
}

inline void spawn_primary_ray(
    thread PathState& ps,
    float3 pixel_base,
    float2 cp_shift,
    uint pixel_index,
    uint sample_idx,
    uint wave_phase,
    constant MetalUniforms& u
) {
    uint rng = pcg_hash(pixel_index ^ (sample_idx * 2654435761u + 1u)) | 1u;
    float sf = float(sample_idx);
    float jx = fract(fma(sf, R2_A, cp_shift.x));
    float jy = fract(fma(sf, R2_B, cp_shift.y));

    float3 dir = normalize(pixel_base + u.cam_horizontal.xyz * jx + u.cam_vertical.xyz * jy);
    float3 orig = u.cam_pos.xyz;

    if (FC_HAS_DOF) {
        float3 focus_pt = orig + dir * (u.focus_distance / dot(dir, u.cam_forward.xyz));
        half angle = half(TWO_PI * rand_f(rng));
        float rad = sqrt(rand_f(rng)) * u.aperture_radius;
        half ca;
        half sa = sincos(angle, ca);
        orig = orig + u.cam_right.xyz * (float(ca) * rad) + u.cam_up.xyz * (float(sa) * rad);
        dir = normalize(focus_pt - orig);
    }

    ps.ray_orig = orig;
    ps.ray_dir = dir;
    ps.throughput = half3(1.0h);
    ps.path_rad = half3(0.0h);
    ps.prev_bsdf_pdf = 1.0h;
    ps.bounce_flags = ushort(0x100u | ((wave_phase & 3u) << 9u));
    ps.rng = rng;
}

inline bool step_path(
    thread PathState& ps,
    constant MetalUniforms& u,
    device const float4* grid_cell_spheres,
    device const MetalSphereShade* sphere_shade,
    device const uint* grid_cells,
    device const ushort* grid_cell_ids,
    device const uint* grid_tri_cells,
    device const ushort* grid_tri_refs,
    device const MetalDirectTri* grid_tris,
    device const MetalTriShading* tri_shading,
    device const MetalMaterial* materials,
    device const MetalEnvAlias* env_alias,
    primitive_acceleration_structure tri_accel,
    texturecube<half, access::sample> env_cube,
    sampler env_sampler
) {
    const bool has_lights = (FC_LIGHT_COUNT > 0u);
    const float p_pick_light = (has_lights && FC_HAS_ENV_MAP) ? 0.25f : (has_lights ? 1.0f : 0.0f);
    const float p_pick_env   = (has_lights && FC_HAS_ENV_MAP) ? 0.75f : (FC_HAS_ENV_MAP ? 1.0f : 0.0f);

    const uint bounce = uint(ps.bounce_flags & 0xFFu);
    const bool prev_was_delta = (ps.bounce_flags & 0x100u) != 0u;
    const uint wave_phase = uint((ps.bounce_flags >> 9u) & 3u);

    SceneHit sh = intersect_scene(
        ps.ray_orig, ps.ray_dir, SHADOW_EPSILON, MISS_T,
        u, grid_cell_spheres, grid_cells, grid_cell_ids, grid_tri_cells, grid_tri_refs, grid_tris, tri_accel
    );

    if (!sh.hit) {
        if (!FC_HAS_ENV_MAP) {
            ps.path_rad += half3(min(float3(ps.throughput) * float3(eval_procedural_sky_h(half3(ps.ray_dir))), float3(FIREFLY_CLAMP)));
        } else {
            float3 rot_dir = rotate_y_fwd(ps.ray_dir, u.env_rot_cos, u.env_rot_sin);
            float3 env_col = float3(env_cube.sample(env_sampler, rot_dir, level(0.0f)).xyz);
            float mis = 1.0f;
            if (!prev_was_delta) {
                float env_pdf = p_pick_env * env_oct_pdf(rot_dir, u, env_alias);
                mis = power_heuristic(float(ps.prev_bsdf_pdf), env_pdf);
            }
            float3 add = float3(ps.throughput) * env_col * mis;
            ps.path_rad += half3(min(add, float3(FIREFLY_CLAMP)));
        }
        return true;
    }

    float3 hit_point = ps.ray_orig + ps.ray_dir * sh.t;
    half3 outward_normal;
    uint mat_idx;

    if (sh.prim_type == 0u) {
        MetalSphereShade ss = sphere_shade[sh.prim_index];
        outward_normal = half3((hit_point - float3(ss.center)) * ss.inv_radius);
        mat_idx = ss.material_index;
    } else if (FC_DIRECT_TRIS > 0u && sh.prim_type == 2u) {
        MetalDirectTri dt = u.direct_tris[sh.prim_index];
        outward_normal = half3(float3(dt.normal));
        mat_idx = dt.material_index;
    } else if (FC_GRID_HAS_TRIS && sh.prim_type == 3u) {
        MetalDirectTri gt = grid_tris[sh.prim_index];
        outward_normal = half3(float3(gt.normal));
        mat_idx = gt.material_index;
    } else {
        MetalTriShading ts = tri_shading[sh.prim_index];
        if (ts.has_normals == 1u) {
            half bx = half(sh.bary.x);
            half by = half(sh.bary.y);
            half bw = 1.0h - bx - by;
            outward_normal = normalize(half3(ts.n0) * bw + half3(ts.n1) * bx + half3(ts.n2) * by);
        } else {
            outward_normal = half3(ts.n0);
        }
        mat_idx = uint(ts.material_index);
    }

    half3 rdir_h = half3(ps.ray_dir);
    bool front_face = dot(rdir_h, outward_normal) < 0.0h;
    half3 hit_normal = front_face ? outward_normal : -outward_normal;

    ushort mat_type;
    half mat_roughness;
    half mat_ior;
    half3 surf_color;
    {
        MetalMaterial mat = materials[mat_idx];
        mat_type = mat.meta.x;
        if (mat_type == MAT_EMISSIVE) {
            float mis = 1.0f;
            if (has_lights && !prev_was_delta && sh.prim_type == 0u) {
                for (uint li = 0u; li < FC_LIGHT_COUNT; li++) {
                    if (u.lights[li].sphere_index == sh.prim_index) {
                        float4 cr = u.lights[li].center_radius;
                        float light_pdf = p_pick_light * sphere_solid_angle_pdf(ps.ray_orig, cr.xyz, cr.w) / float(FC_LIGHT_COUNT);
                        mis = power_heuristic(float(ps.prev_bsdf_pdf), light_pdf);
                        break;
                    }
                }
            }
            float3 add = float3(ps.throughput) * float3(mat.emission_ior.xyz) * mis;
            ps.path_rad += half3(min(add, float3(FIREFLY_CLAMP)));
            return true;
        }
        mat_roughness = mat.albedo_roughness.w;
        mat_ior = mat.emission_ior.w;
        surf_color = evaluate_texture(mat, hit_point);
    }

    bool supports_nee = (mat_type == MAT_DIFFUSE) || (FC_HAS_GLOSSY && mat_type == MAT_GLOSSY);
    if (supports_nee && (has_lights || FC_HAS_ENV_MAP)) {
        bool pick_light;
        if (!has_lights) {
            pick_light = false;
        } else if (!FC_HAS_ENV_MAP) {
            pick_light = true;
        } else if (u.samples_per_dispatch >= 128u) {
            // Exact 25%/75% wave-coherent split keeps all 32 SIMD lanes on the same NEE branch.
            pick_light = (((wave_phase + bounce) & 3u) == 0u);
        } else {
            pick_light = (rand_f(ps.rng) < p_pick_light);
        }

        float3 nee_dir = float3(0.0f);
        float nee_t_max = MISS_T;
        float nee_pdf = 0.0f;
        float3 nee_vec = float3(0.0f); // light emission (if light) OR local_dir (if env)
        bool nee_is_env = false;

        if (pick_light) {
            uint li = (FC_LIGHT_COUNT == 1u) ? 0u : min(uint(rand_f(ps.rng) * float(FC_LIGHT_COUNT)), FC_LIGHT_COUNT - 1u);
            MetalLight light = u.lights[li];
            float3 to_center = light.center_radius.xyz - (hit_point + float3(hit_normal) * RAY_ORIGIN_BIAS);
            float radius = light.center_radius.w;

            if (dot(to_center, float3(hit_normal)) + radius > 0.0f) {
                float dist_sq = dot(to_center, to_center);
                float r_sq = radius * radius;
                if (dist_sq > r_sq) {
                    float one_minus_cos = sphere_one_minus_cos_max(dist_sq, radius);
                    float cone_pdf = INV_TWO_PI / max(one_minus_cos, 1e-12f);
                    float cos_theta = 1.0f - rand_f(ps.rng) * one_minus_cos;
                    float sin_theta_sq = max(0.0f, 1.0f - cos_theta * cos_theta);
                    float sin_theta = sqrt(sin_theta_sq);
                    half phi = half(TWO_PI * rand_f(ps.rng));
                    half cp;
                    half sp = sincos(phi, cp);
                    float inv_dist = rsqrt(dist_sq);
                    float dist = dist_sq * inv_dist;
                    float3 w_dir = to_center * inv_dist;
                    float3 light_dir = make_onb_f(w_dir) * float3(float(cp) * sin_theta, float(sp) * sin_theta, cos_theta);

                    float disc = max(0.0f, r_sq - dist_sq * sin_theta_sq);
                    float t_light = dist * cos_theta - sqrt(disc);
                    if (t_light > 2.0f * SHADOW_EPSILON) {
                        nee_dir = light_dir;
                        nee_t_max = t_light - 2.0f * SHADOW_EPSILON;
                        nee_pdf = p_pick_light * cone_pdf / float(FC_LIGHT_COUNT);
                        nee_vec = float3(light.emission);
                    }
                }
            }
        } else if (FC_HAS_ENV_MAP) {
            uint aw = u.alias_size.x;
            uint ah = u.alias_size.y;
            uint n = aw * ah;
            uint col = min(uint(rand_f(ps.rng) * float(n)), n - 1u);
            MetalEnvAlias entry = env_alias[col];
            bool accept = (rand_f(ps.rng) < float(entry.accept_prob_u16) * (1.0f / 65535.0f));
            uint idx = accept ? col : uint(entry.alias_idx);
            float pmf_scaled = float(accept ? entry.pmf_scaled : entry.alias_pmf_scaled);

            uint tx = idx % aw;
            uint ty = idx / aw;
            float2 oct_uv = float2(
                (float(tx) + rand_f(ps.rng)) / float(aw),
                (float(ty) + rand_f(ps.rng)) / float(ah)
            );
            float ql;
            float3 local_dir = oct_uv_to_dir(oct_uv, ql);
            nee_dir = rotate_y_inv(local_dir, u.env_rot_cos, u.env_rot_sin);
            nee_t_max = MISS_T;
            nee_pdf = p_pick_env * pmf_scaled * (ql * ql * ql);
            nee_vec = local_dir;
            nee_is_env = true;
        }

        if (nee_pdf > 0.0f) {
            float ndotl = float(dot(hit_normal, half3(nee_dir)));
            if (ndotl > 1e-5f) {
                float3 brdf_cos;
                float bsdf_pdf;
                eval_brdf_and_pdf(mat_type, mat_roughness, surf_color, rdir_h, hit_normal, half3(nee_dir), ndotl, brdf_cos, bsdf_pdf);
                if (bsdf_pdf > 0.0f) {
                    float mis = power_heuristic(nee_pdf, bsdf_pdf);
                    float3 weight = float3(ps.throughput) * brdf_cos * (mis / nee_pdf);
                    if (max3(weight) >= 1e-6f) {
                        float3 rad = (FC_HAS_ENV_MAP && nee_is_env)
                            ? float3(env_cube.sample(env_sampler, nee_vec, level(0.0f)).xyz)
                            : nee_vec;
                        float3 contrib = weight * rad;
                        if (max3(contrib) >= SHADOW_CULL_EPS) {
                            half3 clamped_contrib = half3(min(contrib, float3(FIREFLY_CLAMP)));
                            if (!intersect_shadow(
                                hit_point + float3(hit_normal) * RAY_ORIGIN_BIAS,
                                nee_dir, SHADOW_EPSILON, nee_t_max,
                                u, grid_cell_spheres, grid_cells, grid_tri_cells, grid_tri_refs, grid_tris, tri_accel
                            )) {
                                ps.path_rad += clamped_contrib;
                            }
                        }
                    }
                }
            }
        }
    }

    if (bounce >= FC_MAX_BOUNCES) {
        return true;
    }

    float3 hit_n_f = float3(hit_normal);
    float3 next_orig = hit_point + hit_n_f * RAY_ORIGIN_BIAS;
    float3 next_dir = float3(0.0f);
    half3 atten = half3(0.0h);
    float bsdf_pdf = 1.0f;
    bool is_delta = true;
    bool scattered = false;

    if (mat_type == MAT_DIFFUSE) {
        float ndotl;
        next_dir = sample_cosine_hemisphere(hit_normal, ps.rng, ndotl);
        atten = surf_color;
        bsdf_pdf = ndotl * INV_PI;
        is_delta = false;
        scattered = true;
    } else if (FC_HAS_SPECULAR && mat_type == MAT_SPECULAR) {
        next_dir = reflect(ps.ray_dir, hit_n_f);
        if (dot(next_dir, hit_n_f) > 0.0f) {
            atten = surf_color;
            scattered = true;
        }
    } else if (FC_HAS_GLOSSY && mat_type == MAT_GLOSSY) {
        half3 v = -rdir_h;
        float ndotv = float(dot(hit_normal, v));
        if (ndotv > 1e-4f) {
            float alpha = ggx_alpha(float(mat_roughness));
            half3x3 onb = make_onb_h(hit_normal);
            half3 ve = transpose(onb) * v;
            half3 h_local = sample_ggx_vndf(ve, alpha, ps.rng);
            half3 h = onb * h_local;
            half3 l = reflect(-v, h);
            float ndotl = float(dot(hit_normal, l));
            if (ndotl > 1e-4f) {
                float ndoth = max(float(dot(hit_normal, h)), 0.0f);
                half vdoth = max(dot(v, h), 0.0h);
                half3 f = fresnel_schlick_metal(surf_color, vdoth);
                float lv = smith_lambda(ndotv, alpha);
                float ll = smith_lambda(ndotl, alpha);
                float g1_v = 1.0f / (1.0f + lv);
                half weight_g = half((1.0f + lv) / (1.0f + lv + ll));
                float d = ggx_ndf(ndoth, alpha);
                next_dir = normalize(float3(l));
                atten = f * weight_g;
                bsdf_pdf = g1_v * d * (0.25f / ndotv);
                is_delta = false;
                scattered = true;
            }
        }
    } else if (FC_HAS_DIELECTRIC && mat_type == MAT_DIELECTRIC) {
        float ior = float(mat_ior);
        float ratio = front_face ? (1.0f / ior) : ior;
        float cos_theta = min(dot(-ps.ray_dir, hit_n_f), 1.0f);
        float sin_theta = sqrt(max(0.0f, 1.0f - cos_theta * cos_theta));
        bool cannot_refract = (ratio * sin_theta) > 1.0f;
        float r0 = (1.0f - ratio) / (1.0f + ratio);
        r0 = r0 * r0;
        float reflectance = r0 + (1.0f - r0) * float(pow5h(half(1.0f - cos_theta)));

        if (cannot_refract || reflectance > rand_f(ps.rng)) {
            next_dir = reflect(ps.ray_dir, hit_n_f);
        } else {
            float3 r_perp = (ps.ray_dir + hit_n_f * cos_theta) * ratio;
            float3 r_par = hit_n_f * (-sqrt(abs(1.0f - dot(r_perp, r_perp))));
            next_dir = r_perp + r_par;
        }
        next_dir = normalize(next_dir);
        float3 bias = (dot(next_dir, hit_n_f) > 0.0f ? hit_n_f : -hit_n_f) * RAY_ORIGIN_BIAS;
        next_orig = hit_point + bias;
        atten = surf_color;
        scattered = true;
    }

    if (!scattered) {
        return true;
    }

    ps.throughput *= atten;
    ps.prev_bsdf_pdf = half(min(bsdf_pdf, 65000.0f));

    half max_t = max(ps.throughput.x, max(ps.throughput.y, ps.throughput.z));
    if (max_t < 1e-4h) {
        return true;
    }
    if (bounce >= MIN_BOUNCES_BEFORE_RR) {
        float survival = clamp(float(max_t), 0.05f, 0.95f);
        if (rand_f(ps.rng) > survival) {
            return true;
        }
        ps.throughput *= half(1.0f / survival);
    }

    ps.ray_orig = next_orig;
    ps.ray_dir = next_dir;
    ps.bounce_flags = ushort((bounce + 1u) | (is_delta ? 0x100u : 0u) | (wave_phase << 9u));
    return false;
}

kernel void trace_simd_pool(
    uint2 tg_id [[threadgroup_position_in_grid]],
    uint lane_id [[thread_index_in_simdgroup]],
    uint sg_id [[simdgroup_index_in_threadgroup]],
    constant MetalUniforms& u [[buffer(0)]],
    device const float4* grid_cell_spheres [[buffer(1)]],
    device const MetalSphereShade* sphere_shade [[buffer(2)]],
    device const uint* grid_cells [[buffer(3)]],
    device const MetalTriShading* tri_shading [[buffer(4)]],
    device const MetalMaterial* materials [[buffer(5)]],
    device float4* accumulation [[buffer(6)]],
    device const MetalEnvAlias* env_alias [[buffer(7)]],
    primitive_acceleration_structure tri_accel [[buffer(8)]],
    device const ushort* grid_cell_ids [[buffer(9)]],
    device const MetalDirectTri* grid_tris [[buffer(10)]],
    device const uint* grid_tri_cells [[buffer(11)]],
    device const ushort* grid_tri_refs [[buffer(12)]],
    texturecube<half, access::sample> env_cube [[texture(0)]],
    sampler env_sampler [[sampler(0)]]
) {
    uint2 pixel = tg_id * 2u + uint2(sg_id & 1u, sg_id >> 1u);
    if (pixel.x >= u.image_size.x || pixel.y >= u.image_size.y) {
        return;
    }

    const PixelContext ctx = make_pixel_context(pixel, u);
    const uint total_batch = u.samples_per_dispatch;

    float3 lane_sum = float3(0.0f);
    PathState ps;
    ps.rng = 1u;

    uint next_sample = min(32u, total_batch);
    bool active = false;
    if (lane_id < total_batch) {
        spawn_primary_ray(ps, ctx.pixel_base, ctx.cp_shift, ctx.pixel_index, u.sample_index + lane_id, 0u, u);
        active = true;
    }

    while (true) {
        if (active) {
            bool terminated = step_path(
                ps, u, grid_cell_spheres, sphere_shade, grid_cells, grid_cell_ids,
                grid_tri_cells, grid_tri_refs, grid_tris,
                tri_shading, materials, env_alias, tri_accel, env_cube, env_sampler
            );
            if (terminated) {
                float3 rad = float3(ps.path_rad);
                float3 safe_col = select(float3(0.0f), rad, isfinite(rad) & (rad >= 0.0f));
                lane_sum += min(safe_col, float3(FIREFLY_CLAMP));
                active = false;
            }
        }

        uint active_cnt = simd_sum(uint(active));
        if (next_sample < total_batch) {
            if (active_cnt <= POOL_REFILL_MAX_ACTIVE) {
                uint offset = (active_cnt == 0u) ? lane_id : simd_prefix_exclusive_sum(uint(!active));
                uint taken = 32u - active_cnt;
                if (!active) {
                    uint my_sample = next_sample + offset;
                    if (my_sample < total_batch) {
                        spawn_primary_ray(ps, ctx.pixel_base, ctx.cp_shift, ctx.pixel_index, u.sample_index + my_sample, my_sample >> 5u, u);
                        active = true;
                    }
                }
                next_sample += taken;
            }
        } else if (active_cnt == 0u) {
            break;
        }
    }

    float3 pixel_sum = float3(
        simd_sum(lane_sum.x),
        simd_sum(lane_sum.y),
        simd_sum(lane_sum.z)
    );
    if (lane_id == 0u) {
        float3 new_acc = (u.sample_index == 0u) ? pixel_sum : (accumulation[ctx.pixel_index].xyz + pixel_sum);
        accumulation[ctx.pixel_index] = float4(new_acc, 1.0f);
    }
}

kernel void trace_main(
    uint2 pixel [[thread_position_in_grid]],
    constant MetalUniforms& u [[buffer(0)]],
    device const float4* grid_cell_spheres [[buffer(1)]],
    device const MetalSphereShade* sphere_shade [[buffer(2)]],
    device const uint* grid_cells [[buffer(3)]],
    device const MetalTriShading* tri_shading [[buffer(4)]],
    device const MetalMaterial* materials [[buffer(5)]],
    device float4* accumulation [[buffer(6)]],
    device const MetalEnvAlias* env_alias [[buffer(7)]],
    primitive_acceleration_structure tri_accel [[buffer(8)]],
    device const ushort* grid_cell_ids [[buffer(9)]],
    device const MetalDirectTri* grid_tris [[buffer(10)]],
    device const uint* grid_tri_cells [[buffer(11)]],
    device const ushort* grid_tri_refs [[buffer(12)]],
    texturecube<half, access::sample> env_cube [[texture(0)]],
    sampler env_sampler [[sampler(0)]]
) {
    if (pixel.x >= u.image_size.x || pixel.y >= u.image_size.y) {
        return;
    }

    const PixelContext ctx = make_pixel_context(pixel, u);
    const uint total_batch = u.samples_per_dispatch;

    float3 batch_sum = float3(0.0f);
    PathState ps;
    ps.rng = 1u;

    uint sample_done = 0u;
    bool need_new_ray = true;

    while (sample_done < total_batch) {
        if (need_new_ray) {
            spawn_primary_ray(ps, ctx.pixel_base, ctx.cp_shift, ctx.pixel_index, u.sample_index + sample_done, sample_done & 3u, u);
            need_new_ray = false;
        }
        bool terminated = step_path(
            ps, u, grid_cell_spheres, sphere_shade, grid_cells, grid_cell_ids,
            grid_tri_cells, grid_tri_refs, grid_tris,
            tri_shading, materials, env_alias, tri_accel, env_cube, env_sampler
        );
        if (terminated) {
            float3 rad = float3(ps.path_rad);
            float3 safe_col = select(float3(0.0f), rad, isfinite(rad) & (rad >= 0.0f));
            batch_sum += min(safe_col, float3(FIREFLY_CLAMP));
            sample_done += 1u;
            need_new_ray = true;
        }
    }

    float3 new_acc = (u.sample_index == 0u) ? batch_sum : (accumulation[ctx.pixel_index].xyz + batch_sum);
    accumulation[ctx.pixel_index] = float4(new_acc, 1.0f);
}

kernel void equirect_to_cube(
    uint3 gid [[thread_position_in_grid]],
    texture2d<half, access::sample> eq_tex [[texture(0)]],
    texture2d_array<half, access::write> cube_faces [[texture(1)]],
    sampler eq_sampler [[sampler(0)]]
) {
    uint size = cube_faces.get_width();
    if (gid.x >= size || gid.y >= size || gid.z >= 6u) {
        return;
    }

    float u = (float(gid.x) + 0.5f) / float(size) * 2.0f - 1.0f;
    float v = (float(gid.y) + 0.5f) / float(size) * 2.0f - 1.0f;

    float3 dir;
    switch (gid.z) {
        case 0u: dir = float3( 1.0f, -v, -u); break;
        case 1u: dir = float3(-1.0f, -v,  u); break;
        case 2u: dir = float3( u,  1.0f,  v); break;
        case 3u: dir = float3( u, -1.0f, -v); break;
        case 4u: dir = float3( u, -v,  1.0f); break;
        default: dir = float3(-u, -v, -1.0f); break;
    }
    dir = normalize(dir);

    float theta = acos(clamp(dir.y, -1.0f, 1.0f));
    float phi = atan2(dir.z, dir.x);
    float eu = fract((phi + PI) * INV_TWO_PI);
    float ev = theta * INV_PI;
    half4 col = eq_tex.sample(eq_sampler, float2(eu, ev), level(0.0f));
    cube_faces.write(col, gid.xy, gid.z);
}

inline float3 tonemap_aces(float3 color, float exposure) {
    float3 x = max(color * (exposure * 0.6f), float3(0.0f));
    return clamp((x * (2.51f * x + 0.03f)) / (x * (2.43f * x + 0.59f) + 0.14f), float3(0.0f), float3(1.0f));
}

inline float3 tonemap_reinhard(float3 color, float exposure) {
    float3 exposed = max(color * exposure, float3(0.0f));
    return exposed / (exposed + float3(1.0f));
}

inline float3 linear_to_srgb(float3 c) {
    float3 low = c * 12.92f;
    float3 high = 1.055f * pow(c, float3(1.0f / 2.4f)) - float3(0.055f);
    return select(high, low, c <= float3(0.0031308f));
}

kernel void tonemap_main(
    uint2 pixel [[thread_position_in_grid]],
    constant MetalUniforms& u [[buffer(0)]],
    device const float4* accumulation [[buffer(6)]],
    texture2d<half, access::write> output_texture [[texture(0)]]
) {
    if (pixel.x >= u.image_size.x || pixel.y >= u.image_size.y) {
        return;
    }

    uint pixel_index = pixel.y * u.image_size.x + pixel.x;
    float inv_samples = 1.0f / float(max(u.total_samples, 1u));
    float3 avg = accumulation[pixel_index].xyz * inv_samples;
    float3 mapped = (u.tonemapper == TONEMAP_ACES) ? tonemap_aces(avg, u.exposure) : tonemap_reinhard(avg, u.exposure);
    float3 srgb = linear_to_srgb(clamp(mapped, float3(0.0f), float3(1.0f)));
    output_texture.write(half4(half3(srgb), 1.0h), pixel);
}
