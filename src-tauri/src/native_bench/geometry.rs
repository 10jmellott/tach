use super::QualityTier;
use bytemuck::{Pod, Zeroable};
use std::f32::consts::TAU;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex3D {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl Vertex3D {
    pub const ATTRS: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];

    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex3D>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &Self::ATTRS,
    };
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct InstanceData {
    pub model_0: [f32; 4],
    pub model_1: [f32; 4],
    pub model_2: [f32; 4],
    pub model_3: [f32; 4],
    /// Scene-dependent payload:
    /// - Fur Torus: [shell_fraction, fur_length, quality_octaves, 1.0]
    /// - PBR scenes: [r, g, b, roughness_packed_or_metallic]
    pub color_meta: [f32; 4],
}

impl InstanceData {
    pub const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        3 => Float32x4,
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
    ];

    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<InstanceData>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &Self::ATTRS,
    };
}

#[derive(Copy, Clone, Debug)]
pub struct Mat4(pub [[f32; 4]; 4]);

impl Mat4 {
    pub const fn identity() -> Self {
        Self([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn multiply(self, rhs: Self) -> Self {
        let mut out = [[0.0f32; 4]; 4];
        for c in 0..4 {
            for r in 0..4 {
                out[c][r] = self.0[0][r] * rhs.0[c][0]
                    + self.0[1][r] * rhs.0[c][1]
                    + self.0[2][r] * rhs.0[c][2]
                    + self.0[3][r] * rhs.0[c][3];
            }
        }
        Self(out)
    }

    /// Right-handed perspective projection targeting wgpu's `[0, 1]` NDC Z range.
    pub fn perspective_rh(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fov_y_rad * 0.5).tan();
        let inv_range = 1.0 / (near - far);
        Self([
            [f / aspect.max(0.05), 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, far * inv_range, -1.0],
            [0.0, 0.0, near * far * inv_range, 0.0],
        ])
    }

    pub fn look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Self {
        let f = normalize3(sub3(target, eye));
        let s = normalize3(cross3(f, up));
        let u = cross3(s, f);
        Self([
            [s[0], u[0], -f[0], 0.0],
            [s[1], u[1], -f[1], 0.0],
            [s[2], u[2], -f[2], 0.0],
            [-dot3(s, eye), -dot3(u, eye), dot3(f, eye), 1.0],
        ])
    }

    pub fn rotate_x(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, c, s, 0.0],
            [0.0, -s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn rotate_y(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self([
            [c, 0.0, -s, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [s, 0.0, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn rotate_z(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self([
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn from_scale_rotation_translation(
        scale: [f32; 3],
        rot_xyz: [f32; 3],
        trans: [f32; 3],
    ) -> Self {
        let rot = Self::rotate_y(rot_xyz[1])
            .multiply(Self::rotate_x(rot_xyz[0]))
            .multiply(Self::rotate_z(rot_xyz[2]));
        let s = Self([
            [scale[0], 0.0, 0.0, 0.0],
            [0.0, scale[1], 0.0, 0.0],
            [0.0, 0.0, scale[2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let mut out = rot.multiply(s);
        out.0[3] = [trans[0], trans[1], trans[2], 1.0];
        out
    }
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// Deterministic xorshift32 PRNG for repeatable procedural instance layouts.
struct DetRng(u32);

impl DetRng {
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }
}

/// Generates a FurMark-style multi-shell torus mesh and layered fur shell instances.
pub fn build_fur_torus(quality: QualityTier) -> (Vec<Vertex3D>, Vec<u32>, Vec<InstanceData>) {
    let (u_segs, v_segs, shells, octaves) = match quality {
        QualityTier::Low => (64u32, 32u32, 24u32, 3.0f32),
        QualityTier::Medium => (96, 48, 48, 4.0),
        QualityTier::High => (128, 64, 72, 6.0),
        QualityTier::Ultra => (160, 80, 104, 7.0),
        QualityTier::Extreme => (200, 100, 144, 8.0),
    };

    let major_r = 1.45f32;
    let minor_r = 0.56f32;
    let mut vertices = Vec::with_capacity(((u_segs + 1) * (v_segs + 1)) as usize);
    let mut indices = Vec::with_capacity((u_segs * v_segs * 6) as usize);

    for iu in 0..=u_segs {
        let u_frac = iu as f32 / u_segs as f32;
        let u = u_frac * TAU;
        let (su, cu) = u.sin_cos();
        for iv in 0..=v_segs {
            let v_frac = iv as f32 / v_segs as f32;
            let v = v_frac * TAU;
            let (sv, cv) = v.sin_cos();
            let ring_r = major_r + minor_r * cv;
            let position = [ring_r * cu, minor_r * sv, ring_r * su];
            let normal = normalize3([cv * cu, sv, cv * su]);
            vertices.push(Vertex3D {
                position,
                normal,
                uv: [u_frac * 6.0, v_frac * 2.5],
            });
        }
    }

    let stride = v_segs + 1;
    for iu in 0..u_segs {
        for iv in 0..v_segs {
            let a = iu * stride + iv;
            let b = (iu + 1) * stride + iv;
            let c = (iu + 1) * stride + (iv + 1);
            let d = iu * stride + (iv + 1);
            indices.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }

    let fur_length = 0.42f32;
    let id = Mat4::identity().0;
    let instances = (0..shells)
        .map(|i| {
            let frac = if shells > 1 {
                i as f32 / (shells - 1) as f32
            } else {
                0.0
            };
            InstanceData {
                model_0: id[0],
                model_1: id[1],
                model_2: id[2],
                model_3: id[3],
                color_meta: [frac, fur_length, octaves, 1.0],
            }
        })
        .collect();

    (vertices, indices, instances)
}

fn geometry_knot_dims(quality: QualityTier) -> (u32, u32, u32) {
    match quality {
        QualityTier::Low => (288u32, 40u32, 1_600u32),
        QualityTier::Medium => (432, 56, 6_400),
        QualityTier::High => (648, 80, 19_200),
        QualityTier::Ultra => (864, 104, 48_000),
        QualityTier::Extreme => (1_080, 128, 96_000),
    }
}

/// Generates a high-polygon (3, 5) torus knot core plus instanced orbital octahedron crystals.
pub fn build_geometry_knot(quality: QualityTier) -> (Vec<Vertex3D>, Vec<u32>, Vec<InstanceData>) {
    let (u_segs, v_segs, orbital_count) = geometry_knot_dims(quality);

    let mut vertices = Vec::with_capacity(((u_segs + 1) * (v_segs + 1) + 24) as usize);
    let mut indices = Vec::with_capacity((u_segs * v_segs * 6 + 60) as usize);

    let knot_pos = |t: f32| -> [f32; 3] {
        let p = 3.0f32;
        let q = 5.0f32;
        let r = (q * t).cos() + 2.2;
        let x = 0.55 * r * (p * t).cos();
        let y = 0.72 * (q * t).sin();
        let z = 0.55 * r * (p * t).sin();
        [x, y, z]
    };

    let tube_r = 0.24f32;
    let eps = 0.002f32;
    for iu in 0..=u_segs {
        let u_frac = iu as f32 / u_segs as f32;
        let t = u_frac * TAU;
        let center = knot_pos(t);
        let tangent = normalize3(sub3(knot_pos(t + eps), knot_pos(t - eps)));
        let ref_up = if tangent[1].abs() > 0.92 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let binormal = normalize3(cross3(tangent, ref_up));
        let normal_axis = normalize3(cross3(binormal, tangent));

        for iv in 0..=v_segs {
            let v_frac = iv as f32 / v_segs as f32;
            let v = v_frac * TAU;
            let (sv, cv) = v.sin_cos();
            let n = normalize3([
                normal_axis[0] * cv + binormal[0] * sv,
                normal_axis[1] * cv + binormal[1] * sv,
                normal_axis[2] * cv + binormal[2] * sv,
            ]);
            vertices.push(Vertex3D {
                position: [
                    center[0] + n[0] * tube_r,
                    center[1] + n[1] * tube_r,
                    center[2] + n[2] * tube_r,
                ],
                normal: n,
                uv: [u_frac * 18.0, v_frac * 2.0],
            });
        }
    }

    let stride = v_segs + 1;
    for iu in 0..u_segs {
        for iv in 0..v_segs {
            let a = iu * stride + iv;
            let b = (iu + 1) * stride + iv;
            let c = (iu + 1) * stride + (iv + 1);
            let d = iu * stride + (iv + 1);
            indices.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }

    // Center hero instance (the torus knot itself)
    let mut instances = Vec::with_capacity(orbital_count as usize + 1);
    let id = Mat4::identity().0;
    instances.push(InstanceData {
        model_0: id[0],
        model_1: id[1],
        model_2: id[2],
        model_3: id[3],
        color_meta: [0.85, 0.62, 0.25, 0.20], // warm brushed gold, low roughness
    });

    // Instanced orbital crystals using a compact low-poly octahedron appended directly to mesh
    let crystal_base = vertices.len() as u32;
    let crystal_pts: [[f32; 3]; 6] = [
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, -1.0, 0.0],
    ];
    let faces: [[usize; 3]; 8] = [
        [0, 2, 1],
        [0, 3, 2],
        [0, 4, 3],
        [0, 1, 4],
        [5, 1, 2],
        [5, 2, 3],
        [5, 3, 4],
        [5, 4, 1],
    ];
    let crystal_idx_start = indices.len();
    for (f_i, f) in faces.iter().enumerate() {
        let p0 = crystal_pts[f[0]];
        let p1 = crystal_pts[f[1]];
        let p2 = crystal_pts[f[2]];
        let n = normalize3(cross3(sub3(p1, p0), sub3(p2, p0)));
        let base = crystal_base + (f_i as u32) * 3;
        vertices.push(Vertex3D {
            position: p0,
            normal: n,
            uv: [0.5, 1.0],
        });
        vertices.push(Vertex3D {
            position: p1,
            normal: n,
            uv: [0.0, 0.0],
        });
        vertices.push(Vertex3D {
            position: p2,
            normal: n,
            uv: [1.0, 0.0],
        });
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    let _ = crystal_idx_start;

    // Distribute orbital crystals tightly inside a separate instance batch metadata range.
    // Note: The renderer draws index range `0..knot_index_count` for instance 0 and
    // `knot_index_count..total` for instances `1..` (stored via separate metadata helper).
    let mut rng = DetRng(0xA5C3_1947);
    for i in 0..orbital_count {
        let t = (i as f32 / orbital_count as f32) * TAU * 7.0 + rng.next_f32() * 0.15;
        let radius = 2.45 + (rng.next_f32() - 0.5) * 1.45;
        let y = (rng.next_f32() - 0.5) * 2.1 + (t * 0.5).sin() * 0.45;
        let x = radius * t.cos();
        let z = radius * t.sin();
        let s = 0.032 + rng.next_f32() * 0.055;
        let m = Mat4::from_scale_rotation_translation(
            [s, s * (1.2 + rng.next_f32() * 0.8), s],
            [rng.next_f32() * TAU, rng.next_f32() * TAU, rng.next_f32() * TAU],
            [x, y, z],
        )
        .0;
        let cool = rng.next_f32();
        let color = if cool > 0.45 {
            [0.38, 0.72 + cool * 0.22, 0.96, 0.28]
        } else {
            [0.95, 0.52 + cool * 0.45, 0.26, 0.34]
        };
        instances.push(InstanceData {
            model_0: m[0],
            model_1: m[1],
            model_2: m[2],
            model_3: m[3],
            color_meta: color,
        });
    }

    (vertices, indices, instances)
}

/// Returns the knot core index count so the renderer can split hero knot and instanced crystals.
pub fn geometry_knot_core_index_count(quality: QualityTier) -> u32 {
    let (u_segs, v_segs, _) = geometry_knot_dims(quality);
    u_segs * v_segs * 6
}

/// Generates a beveled monolithic unit pillar and deterministic instanced PBR architectural grid.
pub fn build_pbr_grid(quality: QualityTier) -> (Vec<Vertex3D>, Vec<u32>, Vec<InstanceData>) {
    let side = match quality {
        QualityTier::Low => 48usize,
        QualityTier::Medium => 68,
        QualityTier::High => 104,
        QualityTier::Ultra => 136,
        QualityTier::Extreme => 184,
    };

    // Unit box centered on X/Z, spanning Y in [0, 1] with crisp face normals.
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
        // +Y top
        (
            [
                [-0.5, 1.0, 0.5],
                [0.5, 1.0, 0.5],
                [0.5, 1.0, -0.5],
                [-0.5, 1.0, -0.5],
            ],
            [0.0, 1.0, 0.0],
        ),
        // -Y bottom
        (
            [
                [-0.5, 0.0, -0.5],
                [0.5, 0.0, -0.5],
                [0.5, 0.0, 0.5],
                [-0.5, 0.0, 0.5],
            ],
            [0.0, -1.0, 0.0],
        ),
        // +Z front
        (
            [
                [-0.5, 0.0, 0.5],
                [0.5, 0.0, 0.5],
                [0.5, 1.0, 0.5],
                [-0.5, 1.0, 0.5],
            ],
            [0.0, 0.0, 1.0],
        ),
        // -Z back
        (
            [
                [0.5, 0.0, -0.5],
                [-0.5, 0.0, -0.5],
                [-0.5, 1.0, -0.5],
                [0.5, 1.0, -0.5],
            ],
            [0.0, 0.0, -1.0],
        ),
        // +X right
        (
            [
                [0.5, 0.0, 0.5],
                [0.5, 0.0, -0.5],
                [0.5, 1.0, -0.5],
                [0.5, 1.0, 0.5],
            ],
            [1.0, 0.0, 0.0],
        ),
        // -X left
        (
            [
                [-0.5, 0.0, -0.5],
                [-0.5, 0.0, 0.5],
                [-0.5, 1.0, 0.5],
                [-0.5, 1.0, -0.5],
            ],
            [-1.0, 0.0, 0.0],
        ),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for (quad, n) in faces {
        let base = vertices.len() as u32;
        for (p, uv) in quad.iter().zip(uvs.iter()) {
            vertices.push(Vertex3D {
                position: *p,
                normal: n,
                uv: *uv,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    let spacing = 12.0 / side as f32;
    let half = (side as f32 - 1.0) * 0.5;
    let mut rng = DetRng(0x5F37_59DF);
    let mut instances = Vec::with_capacity(side * side);

    for gx in 0..side {
        for gz in 0..side {
            let x = (gx as f32 - half) * spacing;
            let z = (gz as f32 - half) * spacing;
            let dist = (x * x + z * z).sqrt();
            let ridge = (dist * 1.15).cos() * 0.5 + 0.5;
            let h = 0.25 + rng.next_f32() * 1.65 + ridge * 1.15;
            let foot = spacing * (0.62 + rng.next_f32() * 0.22);
            let m = Mat4::from_scale_rotation_translation([foot, h, foot], [0.0, 0.0, 0.0], [x, -1.2, z]).0;
            let t = rng.next_f32();
            let color = if t > 0.72 {
                [0.92, 0.66, 0.30, 0.22] // brushed amber alloy
            } else if t > 0.38 {
                [0.36, 0.66, 0.88, 0.32] // anodized slate blue
            } else {
                [0.64, 0.68, 0.74, 0.48] // satin titanium
            };
            instances.push(InstanceData {
                model_0: m[0],
                model_1: m[1],
                model_2: m[2],
                model_3: m[3],
                color_meta: color,
            });
        }
    }

    (vertices, indices, instances)
}

/// Returns `(texture_dim, array_layers)` for the procedural PBR material texture bank
/// scaled by `QualityTier`, capped by adapter limits for downlevel API compatibility.
///
/// Uncompressed RGBA8 VRAM footprint (at `max_dim >= 2048`):
/// - Low:     256x256 x  2  =   0.5 MB
/// - Medium:  512x512 x  4  =   4.0 MB
/// - High:   1024x1024 x 8  =  32.0 MB
/// - Ultra:  2048x2048 x 16 = 256.0 MB
/// - Extreme:2048x2048 x 32 = 512.0 MB
pub fn material_texture_spec(quality: QualityTier, max_dim: u32, max_layers: u32) -> (u32, u32) {
    let (want_dim, want_layers) = match quality {
        QualityTier::Low => (256u32, 2u32),
        QualityTier::Medium => (512, 4),
        QualityTier::High => (1024, 8),
        QualityTier::Ultra => (2048, 16),
        QualityTier::Extreme => (2048, 32),
    };
    let dim = want_dim.min(max_dim.max(1)).max(1);
    let layers = want_layers.min(max_layers.max(1)).max(1);
    (dim, layers)
}

/// Synthesizes a fast, deterministic, tileable RGBA8 material layer (`dim * dim * 4` bytes):
/// - R: micro-albedo grain / brushed streak variation
/// - G: surface roughness modulation
/// - B: weave / directional edge detail
/// - A: cavity / AO micro-mask
pub fn build_material_texture_layer(dim: u32, layer_idx: u32) -> Vec<u8> {
    let dim_u = dim as usize;
    let mut out = vec![0u8; dim_u * dim_u * 4];
    let seed = layer_idx.wrapping_mul(0x9E37_79B9).wrapping_add(0x85EB_CA6B);
    let streak_shift = (layer_idx % 7) + 1;
    let safe_dim = dim.max(1);
    for y in 0..dim {
        let row_off = (y as usize) * dim_u * 4;
        let by = y.wrapping_mul(3) % safe_dim;
        for x in 0..dim {
            let bx = x.wrapping_mul(streak_shift) % safe_dim;
            let mut h = x.wrapping_mul(0x27D4_EB2D) ^ y.wrapping_mul(0x1656_67B1) ^ seed;
            h ^= h >> 15;
            h = h.wrapping_mul(0x2C1B_3C6D);
            h ^= h >> 12;

            let grain = (h & 0xFF) as u8;
            let weave = ((bx ^ by) & 0xFF) as u8;
            let rough = ((h >> 8) & 0xFF) as u8;
            let ao = 180u8.saturating_add(((h >> 16) & 0x3F) as u8);

            let off = row_off + (x as usize) * 4;
            out[off] = grain.wrapping_add(weave >> 2);
            out[off + 1] = rough.wrapping_add(weave >> 3);
            out[off + 2] = weave;
            out[off + 3] = ao;
        }
    }
    out
}

/// Builds a pure-Rust 5x7 monochrome bitmap font atlas (`512x8` `R8Unorm`) covering ASCII `32..=95`.
/// Each glyph occupies an 8x8 pixel cell so UV lookup is exact integer division without bleeding.
pub fn build_hud_font_atlas() -> (u32, u32, Vec<u8>) {
    let glyph_count = 64u32;
    let width = glyph_count * 8;
    let height = 8u32;
    let mut pixels = vec![0u8; (width * height) as usize];

    for ch in 32u8..=95u8 {
        let rows = glyph_5x7(ch);
        let cell_x = ((ch - 32) as u32) * 8;
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    let px = cell_x + rx + 1;
                    let py = ry as u32;
                    pixels[(py * width + px) as usize] = 255;
                }
            }
        }
    }

    (width, height, pixels)
}

fn glyph_5x7(ch: u8) -> [u8; 7] {
    match ch {
        b' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        b'"' => [0x0A, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'#' => [0x0A, 0x1F, 0x0A, 0x0A, 0x1F, 0x0A, 0x00],
        b'$' => [0x04, 0x0F, 0x14, 0x0E, 0x05, 0x1E, 0x04],
        b'%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        b'&' => [0x0C, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0D],
        b'\'' => [0x04, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        b')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        b'*' => [0x00, 0x04, 0x15, 0x0E, 0x15, 0x04, 0x00],
        b'+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        b',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        b'-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        b'/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        b'0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        b'1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        b'3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        b'4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        b'5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        b'6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        b'7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        b'8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        b'9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        b':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        b';' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x08],
        b'<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        b'=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        b'>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        b'?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        b'@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        b'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        b'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        b'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        b'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        b'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        b'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        b'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        b'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        b'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        b'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        b'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        b'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        b'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        b'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        b'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        b'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        b'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        b'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        b'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        b'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        b'[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        b'\\' => [0x10, 0x10, 0x08, 0x04, 0x02, 0x01, 0x01],
        b']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        b'^' => [0x04, 0x0A, 0x11, 0x00, 0x00, 0x00, 0x00],
        b'_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_valid_mesh(verts: &[Vertex3D], indices: &[u32], instances: &[InstanceData]) {
        assert!(!verts.is_empty());
        assert!(!indices.is_empty());
        assert_eq!(indices.len() % 3, 0);
        assert!(!instances.is_empty());
        for &idx in indices {
            assert!((idx as usize) < verts.len(), "index {idx} out of bounds");
        }
        for v in verts {
            let nlen = (v.normal[0] * v.normal[0]
                + v.normal[1] * v.normal[1]
                + v.normal[2] * v.normal[2])
                .sqrt();
            assert!(nlen.is_finite() && (nlen - 1.0).abs() < 1e-3, "bad normal len: {nlen}");
            assert!(v.position.iter().all(|c| c.is_finite()));
        }
    }

    #[test]
    fn fur_torus_scales_monotonically_across_quality_tiers() {
        let tiers = [
            QualityTier::Low,
            QualityTier::Medium,
            QualityTier::High,
            QualityTier::Ultra,
            QualityTier::Extreme,
        ];
        let mut prev_work = 0usize;
        for q in tiers {
            let (v, idx, inst) = build_fur_torus(q);
            assert_valid_mesh(&v, &idx, &inst);
            let work = idx.len() * inst.len();
            assert!(work > prev_work, "expected fur work to grow at {q:?}");
            prev_work = work;
        }
    }

    #[test]
    fn geometry_knot_and_pbr_grid_validate_and_scale() {
        let tiers = [
            QualityTier::Low,
            QualityTier::Medium,
            QualityTier::High,
            QualityTier::Ultra,
            QualityTier::Extreme,
        ];
        let mut prev_knot = 0usize;
        let mut prev_grid = 0usize;
        for q in tiers {
            let (v, idx, inst) = build_geometry_knot(q);
            assert_valid_mesh(&v, &idx, &inst);
            let core_idx = geometry_knot_core_index_count(q) as usize;
            assert!(core_idx > 0 && core_idx < idx.len());
            let work = core_idx + (idx.len() - core_idx) * (inst.len() - 1);
            assert!(work > prev_knot);
            prev_knot = work;

            let (gv, gidx, ginst) = build_pbr_grid(q);
            assert_valid_mesh(&gv, &gidx, &ginst);
            assert!(ginst.len() > prev_grid);
            prev_grid = ginst.len();
        }
    }

    #[test]
    fn hud_font_atlas_has_expected_dimensions_and_pixels() {
        let (w, h, data) = build_hud_font_atlas();
        assert_eq!(w, 512);
        assert_eq!(h, 8);
        assert_eq!(data.len(), (w * h) as usize);
        let lit = data.iter().filter(|&&b| b > 0).count();
        assert!(lit > 300, "font atlas should contain rendered glyphs");
    }

    #[test]
    fn knot_core_triangles_have_outward_ccw_winding() {
        let (v, idx, _) = build_geometry_knot(QualityTier::Low);
        let core_idx = geometry_knot_core_index_count(QualityTier::Low) as usize;
        assert!(core_idx > 0 && core_idx.is_multiple_of(3));
        for tri in idx[..core_idx].as_chunks::<3>().0 {
            let v0 = &v[tri[0] as usize];
            let v1 = &v[tri[1] as usize];
            let v2 = &v[tri[2] as usize];
            let face_n = cross3(sub3(v1.position, v0.position), sub3(v2.position, v0.position));
            let avg_n = [
                (v0.normal[0] + v1.normal[0] + v2.normal[0]) / 3.0,
                (v0.normal[1] + v1.normal[1] + v2.normal[1]) / 3.0,
                (v0.normal[2] + v1.normal[2] + v2.normal[2]) / 3.0,
            ];
            assert!(
                dot3(face_n, avg_n) > 0.0,
                "knot core triangle {:?} wound inward",
                tri
            );
        }
    }

    #[test]
    fn high_tier_complexity_matches_targets() {
        let (_, _, fur_inst) = build_fur_torus(QualityTier::High);
        assert_eq!(fur_inst.len(), 72);

        let (_, _, knot_inst) = build_geometry_knot(QualityTier::High);
        let knot_core_tris = geometry_knot_core_index_count(QualityTier::High) / 3;
        assert_eq!(knot_inst.len(), 19_201);
        assert!(knot_core_tris >= 100_000, "got {knot_core_tris} core tris");

        let (_, _, grid_inst) = build_pbr_grid(QualityTier::High);
        assert_eq!(grid_inst.len(), 10_816);
    }

    #[test]
    fn material_texture_spec_scales_and_respects_limits() {
        let tiers = [
            QualityTier::Low,
            QualityTier::Medium,
            QualityTier::High,
            QualityTier::Ultra,
            QualityTier::Extreme,
        ];
        let mut prev_bytes = 0u64;
        for q in tiers {
            let (dim, layers) = material_texture_spec(q, 2048, 256);
            let bytes = (dim as u64) * (dim as u64) * 4 * (layers as u64);
            assert!(bytes > prev_bytes, "tier {:?} did not increase texture VRAM", q);
            prev_bytes = bytes;
        }
        assert_eq!(material_texture_spec(QualityTier::Extreme, 512, 4), (512, 4));

        let layer = build_material_texture_layer(32, 1);
        assert_eq!(layer.len(), 32 * 32 * 4);
    }
}
