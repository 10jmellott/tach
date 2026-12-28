//! Cross-backend WGSL shaders compatible with Vulkan (SPIR-V), DirectX 12 (HLSL),
//! OpenGL/GLES3 (GLSL), and Metal (MSL).
//! Strict portability rules:
//! - All uniform structs use 16-byte aligned fields (`mat4x4<f32>`, `vec4<f32>`, `vec4<u32>`).
//! - Zero storage buffers in fragment shaders (required for GLES3/OpenGL downlevel limits).

pub const FUR_TORUS_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    camera_pos: vec4<f32>,
    time_quality: vec4<f32>,
    resolution: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: SceneUniform;

@group(0) @binding(1)
var mat_tex: texture_2d_array<f32>;

@group(0) @binding(2)
var mat_samp: sampler;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) model_0: vec4<f32>,
    @location(4) model_1: vec4<f32>,
    @location(5) model_2: vec4<f32>,
    @location(6) model_3: vec4<f32>,
    @location(7) color_meta: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) shell_meta: vec4<f32>,
};

@vertex
fn vs_main(v: VsIn) -> VsOut {
    let t = u.time_quality.x;
    let shell_frac = v.color_meta.x;
    let fur_len = v.color_meta.y;

    let inst_model = mat4x4<f32>(v.model_0, v.model_1, v.model_2, v.model_3);
    let sway = vec3<f32>(
        sin(t * 2.4 + v.position.y * 2.8) * 0.08,
        -0.16 * shell_frac,
        cos(t * 2.1 + v.position.x * 2.4) * 0.08
    ) * (shell_frac * shell_frac);

    let displaced = v.position + v.normal * (shell_frac * fur_len) + sway;
    let local_pos = inst_model * vec4<f32>(displaced, 1.0);
    let world_pos = u.model * local_pos;
    let n_mat = mat3x3<f32>(u.model[0].xyz, u.model[1].xyz, u.model[2].xyz);
    let world_normal = normalize(n_mat * v.normal);

    var out: VsOut;
    out.clip_pos = u.view_proj * world_pos;
    out.world_pos = world_pos.xyz;
    out.world_normal = world_normal;
    out.uv = v.uv;
    out.shell_meta = v.color_meta;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_main(f: VsOut) -> @location(0) vec4<f32> {
    let t = u.time_quality.x;
    let shell_frac = f.shell_meta.x;
    let octaves = i32(clamp(f.shell_meta.z, 2.0, 8.0));

    let flow_uv = f.uv * vec2<f32>(18.0, 18.0) + vec2<f32>(t * 0.25, -t * 0.18);
    var strand = 0.0;
    var amp = 0.55;
    var freq = 1.0;
    var norm_sum = 0.0;
    for (var i: i32 = 0; i < 8; i = i + 1) {
        if (i >= octaves) {
            break;
        }
        strand += value_noise(flow_uv * freq) * amp;
        norm_sum += amp;
        freq *= 2.05;
        amp *= 0.52;
    }
    strand = strand / max(norm_sum, 0.001);
    let tuft = value_noise(f.uv * 48.0 + vec2<f32>(0.0, t * 0.08)) * 0.65
        + value_noise(f.uv * 96.0 - vec2<f32>(t * 0.06, t * 0.12)) * 0.35;
    let hair_height = mix(strand, tuft, 0.45);
    let threshold = pow(shell_frac, 0.72) * 0.88;
    if (shell_frac > 0.001 && hair_height < threshold) {
        discard;
    }

    let n = normalize(f.world_normal);
    let view_dir = normalize(u.camera_pos.xyz - f.world_pos);
    let light_dir = normalize(vec3<f32>(0.55, 0.78, 0.48));
    let half_vec = normalize(light_dir + view_dir);
    let rim_dir = normalize(vec3<f32>(cos(t * 0.65) * 0.85, 0.35 + sin(t * 0.45) * 0.25, sin(t * 0.65) * 0.85));
    let rim_half = normalize(rim_dir + view_dir);

    // Fiery magma root -> glowing orange mid -> gold tips (classic FurMark palette)
    let layer_count = max(i32(u.time_quality.z), 1);
    let mat_layer = i32(shell_frac * f32(layer_count) + floor(t * 0.5)) % layer_count;
    let mat_detail = textureSampleLevel(mat_tex, mat_samp, f.uv * 4.0 + vec2<f32>(t * 0.04, -t * 0.03), mat_layer, 0.0);
    let core_heat = mix(vec3<f32>(0.18, 0.03, 0.01), vec3<f32>(1.15, 0.28, 0.04), clamp(shell_frac * 1.4, 0.0, 1.0));
    let tip_color = vec3<f32>(1.65, 0.96, 0.24);
    let base_albedo = mix(core_heat, tip_color, smoothstep(0.32, 0.98, shell_frac)) * (0.86 + 0.28 * mat_detail.r);

    // Self-shadowing AO + dual Kajiya-Kay style anisotropic fur sheen
    let ao = mix(0.24, 1.0, shell_frac) * mix(0.85, 1.0, mat_detail.a);
    let n_dot_l = max(dot(n, light_dir), 0.0);
    let wrapped_diff = (dot(n, light_dir) * 0.5 + 0.5);
    let rim_n_dot_l = max(dot(n, rim_dir), 0.0);
    let rim_wrapped = (dot(n, rim_dir) * 0.5 + 0.5);
    let tangent_approx = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.001)));
    let th = dot(tangent_approx, half_vec);
    let sin_th = sqrt(max(1.0 - th * th, 0.0));
    let aniso_spec = pow(sin_th, 18.0) * (0.25 + shell_frac * 0.75);
    let rim_th = dot(tangent_approx, rim_half);
    let rim_sin_th = sqrt(max(1.0 - rim_th * rim_th, 0.0));
    let rim_aniso_spec = pow(rim_sin_th, 22.0) * (0.20 + shell_frac * 0.80);
    let fresnel = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0);

    let emissive = vec3<f32>(1.4, 0.34, 0.05) * (1.0 - shell_frac) * (0.45 + 0.55 * sin(t * 3.0 + f.uv.x * 2.0));
    let lit = base_albedo * ao * (0.32 + wrapped_diff * 0.78 + n_dot_l * 0.32 + rim_wrapped * 0.30 + rim_n_dot_l * 0.22)
        + vec3<f32>(1.0, 0.85, 0.52) * aniso_spec * 0.78
        + vec3<f32>(1.15, 0.62, 0.24) * rim_aniso_spec * 0.45
        + vec3<f32>(1.1, 0.45, 0.14) * fresnel * (0.4 + shell_frac * 0.8)
        + emissive * 0.38;

    let mapped = linear_to_srgb(aces_tonemap(lit));
    return vec4<f32>(mapped, 1.0);
}
"#;

pub const PBR_MESH_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    camera_pos: vec4<f32>,
    time_quality: vec4<f32>,
    resolution: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: SceneUniform;

@group(0) @binding(1)
var mat_tex: texture_2d_array<f32>;

@group(0) @binding(2)
var mat_samp: sampler;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) model_0: vec4<f32>,
    @location(4) model_1: vec4<f32>,
    @location(5) model_2: vec4<f32>,
    @location(6) model_3: vec4<f32>,
    @location(7) color_meta: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color_meta: vec4<f32>,
};

@vertex
fn vs_main(v: VsIn) -> VsOut {
    let inst_model = mat4x4<f32>(v.model_0, v.model_1, v.model_2, v.model_3);
    let combined = u.model * inst_model;
    let world_pos = combined * vec4<f32>(v.position, 1.0);
    let c0 = combined[0].xyz;
    let c1 = combined[1].xyz;
    let c2 = combined[2].xyz;
    let n_mat = mat3x3<f32>(
        cross(c1, c2),
        cross(c2, c0),
        cross(c0, c1),
    );
    let world_normal = normalize(n_mat * v.normal);

    var out: VsOut;
    out.clip_pos = u.view_proj * world_pos;
    out.world_pos = world_pos.xyz;
    out.world_normal = world_normal;
    out.uv = v.uv;
    out.color_meta = v.color_meta;
    return out;
}

const PI: f32 = 3.14159265;

fn distribution_ggx(n: vec3<f32>, h: vec3<f32>, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let n_dot_h = max(dot(n, h), 0.0);
    let n_dot_h2 = n_dot_h * n_dot_h;
    let denom = n_dot_h2 * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 0.0001);
}

fn geometry_schlick_ggx(n_dot_v: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return n_dot_v / max(n_dot_v * (1.0 - k) + k, 0.0001);
}

fn geometry_smith(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32) -> f32 {
    return geometry_schlick_ggx(max(dot(n, v), 0.0), roughness)
        * geometry_schlick_ggx(max(dot(n, l), 0.0), roughness);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn cook_torrance(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, metallic: f32, roughness: f32, radiance: vec3<f32>) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let ndf = distribution_ggx(n, h, roughness);
    let g = geometry_smith(n, v, l, roughness);
    let f = fresnel_schlick(max(dot(h, v), 0.0), f0);
    let spec = (ndf * g * f) / max(4.0 * max(dot(n, v), 0.0) * n_dot_l, 0.0001);
    let k_d = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (k_d * albedo / PI + spec) * radiance * n_dot_l;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(f: VsOut) -> @location(0) vec4<f32> {
    let t = u.time_quality.x;
    let n = normalize(f.world_normal);
    let v = normalize(u.camera_pos.xyz - f.world_pos);

    let layer_count = max(i32(u.time_quality.z), 1);
    let mat_layer = i32(abs(f.color_meta.r * 7.0 + f.color_meta.w * 13.0) + floor(t * 0.25)) % layer_count;
    let mat_detail = textureSampleLevel(mat_tex, mat_samp, f.uv * 6.0, mat_layer, 0.0);
    let grain = sin(f.uv.x * 52.0 + sin(f.uv.y * 18.0) * 1.4) * cos(f.uv.y * 52.0);
    let micro = (0.82 + 0.10 * sin(f.uv.x * 26.0) * cos(f.uv.y * 26.0) + 0.05 * grain) * (0.88 + 0.24 * mat_detail.r);
    let albedo = f.color_meta.xyz * micro;
    let rough_var = 0.08 * sin(f.uv.x * 42.0) * cos(f.uv.y * 36.0 + t * 0.12) + 0.04 * grain + (mat_detail.g - 0.5) * 0.18;
    let roughness = clamp(f.color_meta.w + rough_var, 0.10, 0.94);
    let metallic = 0.84;

    var lo = vec3<f32>(0.0);
    // Two directional lights (key + cool rim)
    lo += cook_torrance(n, v, normalize(vec3<f32>(0.6, 0.85, 0.45)), albedo, metallic, roughness, vec3<f32>(2.1, 1.95, 1.75));
    lo += cook_torrance(n, v, normalize(vec3<f32>(-0.55, 0.45, -0.70)), albedo, metallic, roughness, vec3<f32>(0.85, 1.15, 1.55));

    // Six orbiting dynamic point lights
    let p0 = vec3<f32>(cos(t * 0.9) * 4.2, 2.2, sin(t * 0.9) * 4.2);
    let p1 = vec3<f32>(cos(t * 0.7 + 2.1) * 4.5, -1.0, sin(t * 0.7 + 2.1) * 4.5);
    let p2 = vec3<f32>(cos(-t * 0.6 + 4.2) * 3.8, 3.0, sin(-t * 0.6 + 4.2) * 3.8);
    let p3 = vec3<f32>(cos(t * 0.55 + 1.05) * 5.2, 1.4 + sin(t * 0.8) * 0.8, sin(t * 0.55 + 1.05) * 5.2);
    let p4 = vec3<f32>(cos(-t * 0.75 + 3.14) * 4.9, 2.8 + cos(t * 0.65) * 0.9, sin(-t * 0.75 + 3.14) * 4.9);
    let p5 = vec3<f32>(cos(t * 0.85 + 5.24) * 3.4, -0.6 + sin(t * 0.95) * 1.1, sin(t * 0.85 + 5.24) * 3.4);

    let d0 = p0 - f.world_pos;
    lo += cook_torrance(n, v, normalize(d0), albedo, metallic, roughness, vec3<f32>(12.0, 21.0, 32.0) / (dot(d0, d0) + 2.5));
    let d1 = p1 - f.world_pos;
    lo += cook_torrance(n, v, normalize(d1), albedo, metallic, roughness, vec3<f32>(32.0, 17.0, 7.0) / (dot(d1, d1) + 2.5));
    let d2 = p2 - f.world_pos;
    lo += cook_torrance(n, v, normalize(d2), albedo, metallic, roughness, vec3<f32>(19.0, 27.0, 12.0) / (dot(d2, d2) + 3.0));
    let d3 = p3 - f.world_pos;
    lo += cook_torrance(n, v, normalize(d3), albedo, metallic, roughness, vec3<f32>(26.0, 14.0, 28.0) / (dot(d3, d3) + 2.8));
    let d4 = p4 - f.world_pos;
    lo += cook_torrance(n, v, normalize(d4), albedo, metallic, roughness, vec3<f32>(14.0, 26.0, 22.0) / (dot(d4, d4) + 2.8));
    let d5 = p5 - f.world_pos;
    lo += cook_torrance(n, v, normalize(d5), albedo, metallic, roughness, vec3<f32>(30.0, 22.0, 9.0) / (dot(d5, d5) + 2.6));

    let hemi = mix(vec3<f32>(0.04, 0.05, 0.08), vec3<f32>(0.18, 0.24, 0.34), n.y * 0.5 + 0.5);
    var color = lo + albedo * hemi * 0.60;

    let dist = length(u.camera_pos.xyz - f.world_pos);
    let fog = exp(-dist * 0.065);
    let sky = vec3<f32>(0.03, 0.045, 0.075);
    color = mix(sky, color, clamp(fog, 0.0, 1.0));

    let mapped = pow(aces_tonemap(color), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(mapped, 1.0);
}
"#;

pub const SHADER_TUNNEL_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    camera_pos: vec4<f32>,
    time_quality: vec4<f32>,
    resolution: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: SceneUniform;

@group(0) @binding(1)
var mat_tex: texture_2d_array<f32>;

@group(0) @binding(2)
var mat_samp: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[vid];
    var out: VsOut;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn rot2(a: f32) -> mat2x2<f32> {
    let s = sin(a);
    let c = cos(a);
    return mat2x2<f32>(c, -s, s, c);
}

fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}

fn subvolume_density_parity(pos: vec3<f32>, level_scale: f32) -> f32 {
    let cell = floor(pos * level_scale + vec3<f32>(12.0));
    let sum = cell.x + cell.y + cell.z;
    return fract(sum * 0.5) * 2.0;
}

fn map_scene(pos: vec3<f32>, t: f32) -> vec2<f32> {
    // Centered Menger-like volumetric core with alternating sub-volume density (5 iterations)
    let p = pos;
    let core_half = 1.25;
    var d = sd_box(p, vec3<f32>(core_half, core_half, core_half));
    var s = 1.0;
    for (var m: i32 = 0; m < 5; m = m + 1) {
        let parity = subvolume_density_parity(p / core_half, s * 1.5);
        let level_odd = f32(m - (m / 2) * 2);
        let dense = abs(parity - level_odd) < 0.5;
        let cut = select(0.76, 1.18, dense);

        let scaled = p * s + vec3<f32>(1.0);
        let a = (scaled - floor(scaled * 0.5) * 2.0) - vec3<f32>(1.0);
        s *= 3.0;
        let r = abs(vec3<f32>(1.0) - 3.0 * abs(a));
        let da = max(r.x, r.y);
        let db = max(r.y, r.z);
        let dc = max(r.z, r.x);
        let c = (min(da, min(db, dc)) - cut) / s;
        d = max(d, c);
    }

    // Outer enclosing chamber sphere far outside the camera orbit for spatial depth
    let rib = 0.08 * sin(pos.x * 1.4 + t * 0.2) * cos(pos.y * 1.4) * sin(pos.z * 1.4 - t * 0.15);
    let chamber = 6.8 - length(pos) + rib;
    if (chamber < d) {
        return vec2<f32>(chamber, 2.0);
    }
    return vec2<f32>(d, 1.0);
}

fn sample_subvolume_density(pos: vec3<f32>) -> f32 {
    let core_half = 1.25;
    let p_norm = pos / core_half;
    let p0 = subvolume_density_parity(p_norm, 1.5);
    let p1 = subvolume_density_parity(p_norm, 4.5);
    let p2 = subvolume_density_parity(p_norm, 13.5);
    return p0 * 0.5 + p1 * 0.3 + p2 * 0.2;
}

fn calc_normal(p: vec3<f32>, t: f32) -> vec3<f32> {
    let e = vec2<f32>(0.0012, -0.0012);
    return normalize(
        e.xyy * map_scene(p + e.xyy, t).x +
        e.yyx * map_scene(p + e.yyx, t).x +
        e.yxy * map_scene(p + e.yxy, t).x +
        e.xxx * map_scene(p + e.xxx, t).x
    );
}

fn calc_soft_shadow(ro: vec3<f32>, rd: vec3<f32>, t: f32) -> f32 {
    var shade = 1.0;
    var dist = 0.03;
    for (var i: i32 = 0; i < 16; i = i + 1) {
        let h = map_scene(ro + rd * dist, t).x;
        if (h < 0.0008) {
            return 0.12;
        }
        shade = min(shade, 8.0 * h / dist);
        dist += clamp(h, 0.025, 0.38);
        if (dist > 4.5) {
            break;
        }
    }
    return clamp(shade, 0.12, 1.0);
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(f: VsOut) -> @location(0) vec4<f32> {
    let t = u.time_quality.x;
    let q_lvl = clamp(u.time_quality.y, 0.0, 4.0);
    let max_steps = i32(96.0 + q_lvl * 56.0);

    let res = max(u.resolution.xy, vec2<f32>(1.0, 1.0));
    let aspect = res.x / res.y;
    var ndc = vec2<f32>(f.uv.x * 2.0 - 1.0, 1.0 - f.uv.y * 2.0);
    ndc.x *= aspect;

    // Smoothly orbit camera around the centered core at a safe radius outside max core extent (~2.17)
    let cam_angle = t * 0.35;
    let cam_elev = sin(t * 0.22) * 0.45;
    let cam_radius = 4.2;
    let ro = vec3<f32>(
        cos(cam_elev) * sin(cam_angle),
        sin(cam_elev),
        cos(cam_elev) * cos(cam_angle)
    ) * cam_radius;

    let forward = normalize(-ro);
    let right = normalize(cross(forward, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, forward);
    let rd = normalize(forward * 1.45 + right * ndc.x * 0.85 + up * ndc.y * 0.85);

    var dist_total = 0.0;
    var mat_id = 0.0;
    var glow = 0.0;
    for (var i: i32 = 0; i < 320; i = i + 1) {
        if (i >= max_steps) {
            break;
        }
        let p = ro + rd * dist_total;
        let hit = map_scene(p, t);
        glow += exp(-abs(hit.x) * 10.0) * 0.012;
        if (hit.x < 0.0008) {
            mat_id = hit.y;
            break;
        }
        dist_total += hit.x * 0.62;
        if (dist_total > 18.0) {
            break;
        }
    }

    var color = vec3<f32>(0.02, 0.03, 0.06);
    if (mat_id > 0.5) {
        let p = ro + rd * dist_total;
        let n = calc_normal(p, t);
        let light_dir = normalize(forward * -0.35 + right * 0.68 + up * 0.64);
        let rim_dir = normalize(forward * 0.65 - right * 0.62 + up * 0.35);
        let diff = max(dot(n, light_dir), 0.0);
        let rim_diff = max(dot(n, rim_dir), 0.0);
        let spec = pow(max(dot(reflect(-light_dir, n), -rd), 0.0), 28.0);
        let rim_spec = pow(max(dot(reflect(-rim_dir, n), -rd), 0.0), 18.0);
        let shadow = calc_soft_shadow(p + n * 0.010, light_dir, t);
        let ao0 = clamp(map_scene(p + n * 0.04, t).x / 0.04, 0.08, 1.0);
        let ao1 = clamp(map_scene(p + n * 0.12, t).x / 0.12, 0.12, 1.0);
        let ao2 = clamp(map_scene(p + n * 0.28, t).x / 0.28, 0.18, 1.0);
        let ao3 = clamp(map_scene(p + n * 0.52, t).x / 0.52, 0.24, 1.0);
        let ao = ao0 * 0.35 + ao1 * 0.30 + ao2 * 0.20 + ao3 * 0.15;

        let density_mix = sample_subvolume_density(p);
        let layer_count = max(i32(u.time_quality.z), 1);
        let mat_layer = i32(abs(density_mix * f32(layer_count) * 2.0) + floor(t * 0.25)) % layer_count;
        let tex_uv = p.xz * 0.65 + p.xy * 0.35;
        let mat_detail = textureSampleLevel(mat_tex, mat_samp, tex_uv, mat_layer, 0.0);
        let core_base = mix(vec3<f32>(0.34, 0.62, 0.88), vec3<f32>(0.98, 0.64, 0.22), density_mix) * (0.86 + 0.28 * mat_detail.r);
        let chamber_base = vec3<f32>(0.10, 0.18, 0.32) * (0.84 + 0.32 * mat_detail.b);
        let base = select(chamber_base, core_base, mat_id < 1.5);
        color = base * ao * mix(0.86, 1.0, mat_detail.a) * (0.20 + diff * shadow * 1.15 + rim_diff * 0.34)
            + vec3<f32>(0.95, 0.92, 0.88) * spec * shadow * 0.72
            + vec3<f32>(0.42, 0.72, 1.0) * rim_spec * 0.38;
        color *= exp(-dist_total * 0.055);
    }

    color += mix(vec3<f32>(0.18, 0.55, 1.0), vec3<f32>(1.0, 0.48, 0.16), 0.5 + 0.5 * sin(t * 0.7)) * glow;
    let mapped = pow(aces_tonemap(color), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(mapped, 1.0);
}
"#;

pub const UPSCALER_WGSL: &str = r#"
struct UpscaleUniform {
    /// [src_w, src_h, dst_w, dst_h]
    dims: vec4<f32>,
    /// [sharpness, output_is_srgb, aspect_scale_x, aspect_scale_y]
    params: vec4<f32>,
};

@group(0) @binding(0)
var src_tex: texture_2d<f32>;

@group(0) @binding(1)
var src_samp: sampler;

@group(0) @binding(2)
var<uniform> u: UpscaleUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[vid];
    var out: VsOut;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn srgb_to_linear_if_needed(c: vec3<f32>) -> vec3<f32> {
    if (u.params.y > 0.5) {
        return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
    }
    return c;
}

fn sample_clamped(uv: vec2<f32>) -> vec3<f32> {
    let clamped = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    return textureSampleLevel(src_tex, src_samp, clamped, 0.0).rgb;
}

@fragment
fn fs_blit(f: VsOut) -> @location(0) vec4<f32> {
    let scale = max(u.params.zw, vec2<f32>(0.001, 0.001));
    let mapped_uv = (f.uv - vec2<f32>(0.5)) / scale + vec2<f32>(0.5);
    if (mapped_uv.x < 0.0 || mapped_uv.x > 1.0 || mapped_uv.y < 0.0 || mapped_uv.y > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return vec4<f32>(srgb_to_linear_if_needed(sample_clamped(mapped_uv)), 1.0);
}

@fragment
fn fs_bilinear(f: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(srgb_to_linear_if_needed(sample_clamped(f.uv)), 1.0);
}

fn catmull_rom_w(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t + 2.0 * t2 - t3,
        2.0 - 5.0 * t2 + 3.0 * t3,
        t + 4.0 * t2 - 3.0 * t3,
        -t2 + t3,
    );
}

@fragment
fn fs_bicubic(f: VsOut) -> @location(0) vec4<f32> {
    let src_size = max(u.dims.xy, vec2<f32>(1.0));
    let inv_size = vec2<f32>(1.0) / src_size;
    let tc = f.uv * src_size - vec2<f32>(0.5);
    let base = floor(tc);
    let frac = tc - base;
    let wx = catmull_rom_w(frac.x);
    let wy = catmull_rom_w(frac.y);

    var acc = vec3<f32>(0.0);
    for (var j: i32 = 0; j < 4; j = j + 1) {
        let row_y = (base.y + f32(j) - 0.5) * inv_size.y;
        var row = vec3<f32>(0.0);
        for (var i: i32 = 0; i < 4; i = i + 1) {
            let col_x = (base.x + f32(i) - 0.5) * inv_size.x;
            row += sample_clamped(vec2<f32>(col_x, row_y)) * wx[i];
        }
        acc += row * wy[j];
    }
    return vec4<f32>(srgb_to_linear_if_needed(clamp(acc, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}

@fragment
fn fs_cas(f: VsOut) -> @location(0) vec4<f32> {
    let inv = vec2<f32>(1.0) / max(u.dims.xy, vec2<f32>(1.0));
    let c = sample_clamped(f.uv);
    let n = sample_clamped(f.uv + vec2<f32>(0.0, -inv.y));
    let s = sample_clamped(f.uv + vec2<f32>(0.0, inv.y));
    let w = sample_clamped(f.uv + vec2<f32>(-inv.x, 0.0));
    let e = sample_clamped(f.uv + vec2<f32>(inv.x, 0.0));

    let min_rgb = min(c, min(min(n, s), min(w, e)));
    let max_rgb = max(c, max(max(n, s), max(w, e)));
    let amp = sqrt(clamp(min(min_rgb, vec3<f32>(1.0) - max_rgb) / max(max_rgb, vec3<f32>(0.0001)), vec3<f32>(0.0), vec3<f32>(1.0)));
    let peak = -1.0 / mix(8.0, 5.0, clamp(u.params.x, 0.0, 1.0));
    let w_sharpen = amp * peak;
    let out_rgb = clamp((c + (n + s + w + e) * w_sharpen) / max(vec3<f32>(1.0) + 4.0 * w_sharpen, vec3<f32>(0.0001)), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_to_linear_if_needed(out_rgb), 1.0);
}

fn luma_approx(c: vec3<f32>) -> f32 {
    return 0.5 * c.r + c.g + 0.5 * c.b;
}

/// AMD FidelityFX FSR1-inspired EASU pass (Edge-Adaptive Spatial Upsampling).
@fragment
fn fs_fsr1_easu(f: VsOut) -> @location(0) vec4<f32> {
    let src_size = max(u.dims.xy, vec2<f32>(1.0));
    let inv = vec2<f32>(1.0) / src_size;
    let pp = f.uv * src_size - vec2<f32>(0.5);
    let fp = floor(pp);
    let frac = pp - fp;
    let p0 = (fp + vec2<f32>(0.5)) * inv;

    // 12-tap cross neighborhood
    let b = sample_clamped(p0 + vec2<f32>(0.0, -inv.y));
    let c = sample_clamped(p0 + vec2<f32>(inv.x, -inv.y));
    let e = sample_clamped(p0 + vec2<f32>(-inv.x, 0.0));
    let f_c = sample_clamped(p0);
    let g = sample_clamped(p0 + vec2<f32>(inv.x, 0.0));
    let h = sample_clamped(p0 + vec2<f32>(2.0 * inv.x, 0.0));
    let i = sample_clamped(p0 + vec2<f32>(-inv.x, inv.y));
    let j = sample_clamped(p0 + vec2<f32>(0.0, inv.y));
    let k = sample_clamped(p0 + vec2<f32>(inv.x, inv.y));
    let l = sample_clamped(p0 + vec2<f32>(2.0 * inv.x, inv.y));
    let n = sample_clamped(p0 + vec2<f32>(0.0, 2.0 * inv.y));
    let o = sample_clamped(p0 + vec2<f32>(inv.x, 2.0 * inv.y));

    let lb = luma_approx(b);
    let lc = luma_approx(c);
    let le = luma_approx(e);
    let lf = luma_approx(f_c);
    let lg = luma_approx(g);
    let lh = luma_approx(h);
    let li = luma_approx(i);
    let lj = luma_approx(j);
    let lk = luma_approx(k);
    let ll = luma_approx(l);
    let ln = luma_approx(n);
    let lo = luma_approx(o);

    // Local edge direction and anisotropy strength
    let dir_x = (lg - le) * (1.0 - frac.y) + (lk - li) * frac.y + (lh - lf) * 0.25 + (ll - lj) * 0.25;
    let dir_y = (lj - lb) * (1.0 - frac.x) + (lk - lc) * frac.x + (ln - lf) * 0.25 + (lo - lg) * 0.25;
    let dir_len_sq = dir_x * dir_x + dir_y * dir_y;
    let dir_inv = inverseSqrt(max(dir_len_sq, 1e-6));
    let dir = select(vec2<f32>(1.0, 0.0), vec2<f32>(dir_x, dir_y) * dir_inv, dir_len_sq > 1e-5);
    let grad = clamp(sqrt(dir_len_sq) * 0.6, 0.0, 1.0);

    // Stretch anisotropic Lanczos2 lobe perpendicular to edge
    let lobe_x = mix(1.0, 1.45, grad);
    let lobe_y = mix(1.0, 0.72, grad);
    let perp = vec2<f32>(-dir.y, dir.x);

    var color_sum = vec3<f32>(0.0);
    var weight_sum = 0.0;
    let offsets = array<vec2<f32>, 12>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(2.0, 0.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0), vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, 2.0),  vec2<f32>(1.0, 2.0),
    );
    let colors = array<vec3<f32>, 12>(b, c, e, f_c, g, h, i, j, k, l, n, o);
    for (var idx: i32 = 0; idx < 12; idx = idx + 1) {
        let d = offsets[idx] - frac;
        let rx = dot(d, dir) / lobe_x;
        let ry = dot(d, perp) / lobe_y;
        let d2 = min(rx * rx + ry * ry, 4.0);
        let a = 0.4 * d2 - 1.0;
        let b = 0.25 * d2 - 1.0;
        let w = (25.0 / 16.0 * (a * a) - (25.0 / 16.0 - 1.0)) * (b * b);
        let wc = select(w, 0.0, d2 >= 4.0);
        color_sum += colors[idx] * wc;
        weight_sum += wc;
    }

    let min4 = min(min(f_c, g), min(j, k));
    let max4 = max(max(f_c, g), max(j, k));
    let result = clamp(color_sum / max(weight_sum, 0.0001), min4, max4);
    return vec4<f32>(result, 1.0);
}

/// AMD FidelityFX FSR1-inspired RCAS pass (Robust Contrast-Adaptive Sharpening).
@fragment
fn fs_fsr1_rcas(f: VsOut) -> @location(0) vec4<f32> {
    let inv = vec2<f32>(1.0) / max(u.dims.xy, vec2<f32>(1.0));
    let e = sample_clamped(f.uv);
    let b = sample_clamped(f.uv + vec2<f32>(0.0, -inv.y));
    let d = sample_clamped(f.uv + vec2<f32>(-inv.x, 0.0));
    let g = sample_clamped(f.uv + vec2<f32>(inv.x, 0.0));
    let h = sample_clamped(f.uv + vec2<f32>(0.0, inv.y));

    let mn = min(e, min(min(b, h), min(d, g)));
    let mx = max(e, max(max(b, h), max(d, g)));
    let hit_min = mn / max(4.0 * mx, vec3<f32>(0.0001));
    let hit_max = (vec3<f32>(1.0) - mx) / min(4.0 * mn - vec3<f32>(4.0), vec3<f32>(-0.0001));
    let lobe_rgb = max(-hit_min, hit_max);
    let sharp = clamp(u.params.x, 0.0, 1.0);
    let lobe = clamp(max(lobe_rgb.r, max(lobe_rgb.g, lobe_rgb.b)), -0.25, 0.0) * sharp;
    let out_rgb = clamp((e + (b + d + g + h) * lobe) / max(1.0 + 4.0 * lobe, 0.0001), mn, mx);
    return vec4<f32>(srgb_to_linear_if_needed(out_rgb), 1.0);
}
"#;

pub const HUD_OVERLAY_WGSL: &str = r#"
struct HudUniform {
    /// [viewport_w, viewport_h, progress_frac, output_is_srgb]
    metrics: vec4<f32>,
    /// 4 lines x 64 ASCII bytes packed as 16 vec4<u32> per line (4 chars per u32).
    lines: array<vec4<u32>, 16>,
};

@group(0) @binding(0)
var font_tex: texture_2d<f32>;

@group(0) @binding(1)
var font_samp: sampler;

@group(0) @binding(2)
var<uniform> hud: HudUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) px: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[vid];
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    var out: VsOut;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.px = uv * max(hud.metrics.xy, vec2<f32>(1.0));
    return out;
}

fn fetch_char(line: u32, col: u32) -> u32 {
    // 64 chars per line -> 16 u32s -> 4 vec4<u32> per line
    let vec_idx = line * 4u + (col / 16u);
    let lane = (col / 4u) % 4u;
    let shift = (col % 4u) * 8u;
    let packed = hud.lines[vec_idx][lane];
    return (packed >> shift) & 0xFFu;
}

@fragment
fn fs_hud(f: VsOut) -> @location(0) vec4<f32> {
    let box_min = vec2<f32>(16.0, 16.0);
    let scale = clamp(hud.metrics.y / 720.0, 1.0, 2.5);
    let char_w = 8.0 * scale;
    let char_h = 10.0 * scale;
    let pad = 12.0 * scale;
    let bar_h = 4.0 * scale;
    let box_size = vec2<f32>(64.0 * char_w * 0.72 + pad * 2.0, 4.0 * char_h + pad * 2.0 + bar_h + 6.0 * scale);
    let local = f.px - box_min;

    if (local.x < 0.0 || local.y < 0.0 || local.x > box_size.x || local.y > box_size.y) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    // Crisp translucent border
    let on_border = local.x < 1.5 || local.y < 1.5 || local.x > box_size.x - 1.5 || local.y > box_size.y - 1.5;
    if (on_border) {
        return vec4<f32>(0.98, 0.78, 0.36, 0.65);
    }

    // Progress bar at bottom
    let bar_y = box_size.y - pad * 0.5 - bar_h;
    if (local.y >= bar_y && local.y <= bar_y + bar_h && local.x >= pad && local.x <= box_size.x - pad) {
        let frac = (local.x - pad) / max(box_size.x - pad * 2.0, 1.0);
        if (frac <= clamp(hud.metrics.z, 0.0, 1.0)) {
            return vec4<f32>(0.98, 0.78, 0.36, 0.92);
        }
        return vec4<f32>(0.24, 0.28, 0.36, 0.85);
    }

    // Text cells (4 lines x 64 chars)
    let text_p = local - vec2<f32>(pad, pad * 0.85);
    let glyph_step_x = char_w * 0.72;
    if (text_p.x >= 0.0 && text_p.y >= 0.0) {
        let line_f = floor(text_p.y / char_h);
        let col_f = floor(text_p.x / glyph_step_x);
        if (line_f >= 0.0 && line_f < 4.0 && col_f >= 0.0 && col_f < 64.0) {
            let ch = fetch_char(u32(line_f), u32(col_f));
            if (ch >= 33u && ch <= 95u) {
                let gx = (text_p.x - col_f * glyph_step_x) / glyph_step_x;
                let gy = (text_p.y - line_f * char_h) / (char_h * 0.8);
                if (gx >= 0.0 && gx <= 1.0 && gy >= 0.0 && gy <= 1.0) {
                    let glyph_idx = f32(ch - 32u);
                    let atlas_u = (glyph_idx * 8.0 + gx * 6.0 + 0.5) / 512.0;
                    let atlas_v = clamp(gy * 7.0 + 0.5, 0.0, 7.5) / 8.0;
                    let ink = textureSampleLevel(font_tex, font_samp, vec2<f32>(atlas_u, atlas_v), 0.0).r;
                    if (ink > 0.45) {
                        if (line_f < 1.0) {
                            return vec4<f32>(1.0, 0.84, 0.45, 0.98);
                        }
                        return vec4<f32>(0.93, 0.94, 0.96, 0.95);
                    }
                }
            }
        }
    }

    return vec4<f32>(0.05, 0.07, 0.11, 0.78);
}
"#;
