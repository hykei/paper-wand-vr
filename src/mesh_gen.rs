use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum MeshKind {
    Cube = 0,
    IcoSphere = 1,
    Cylinder = 2,
    Cone = 3,
    Torus = 4,
}

impl MeshKind {
    pub const COUNT: usize = 5;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MeshRange {
    pub index_offset: u32,
    pub index_count: u32,
}

pub struct StaticGeometry {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub ranges: [MeshRange; MeshKind::COUNT],
}

impl StaticGeometry {
    /// Builds all low-poly origami/papercraft primitive meshes into one unified vertex/index buffer.
    pub fn build() -> Self {
        let mut vertices = Vec::with_capacity(1024);
        let mut indices = Vec::with_capacity(2048);
        let mut ranges = [MeshRange::default(); MeshKind::COUNT];

        ranges[MeshKind::Cube as usize] = append_cube(&mut vertices, &mut indices);
        ranges[MeshKind::IcoSphere as usize] = append_icosphere(&mut vertices, &mut indices);
        ranges[MeshKind::Cylinder as usize] = append_cylinder(&mut vertices, &mut indices, 10);
        ranges[MeshKind::Cone as usize] = append_cone(&mut vertices, &mut indices, 8);
        ranges[MeshKind::Torus as usize] = append_torus(&mut vertices, &mut indices, 20, 6, 1.0, 0.08);

        Self {
            vertices,
            indices,
            ranges,
        }
    }
}

fn push_tri(verts: &mut Vec<Vertex>, inds: &mut Vec<u32>, a: Vec3, b: Vec3, c: Vec3, normal: Vec3) {
    let base = verts.len() as u32;
    let n = normal.normalize_or(Vec3::Y).to_array();
    verts.push(Vertex {
        pos: a.to_array(),
        normal: n,
    });
    verts.push(Vertex {
        pos: b.to_array(),
        normal: n,
    });
    verts.push(Vertex {
        pos: c.to_array(),
        normal: n,
    });
    inds.extend_from_slice(&[base, base + 1, base + 2]);
}

/// Unit cube centered at origin (-0.5 .. +0.5 on each axis) with crisp flat normals.
fn append_cube(verts: &mut Vec<Vertex>, inds: &mut Vec<u32>) -> MeshRange {
    let index_offset = inds.len() as u32;
    let h = 0.5;
    let faces: [([Vec3; 4], Vec3); 6] = [
        // +Z
        (
            [
                Vec3::new(-h, -h, h),
                Vec3::new(h, -h, h),
                Vec3::new(h, h, h),
                Vec3::new(-h, h, h),
            ],
            Vec3::Z,
        ),
        // -Z
        (
            [
                Vec3::new(h, -h, -h),
                Vec3::new(-h, -h, -h),
                Vec3::new(-h, h, -h),
                Vec3::new(h, h, -h),
            ],
            Vec3::NEG_Z,
        ),
        // +X
        (
            [
                Vec3::new(h, -h, h),
                Vec3::new(h, -h, -h),
                Vec3::new(h, h, -h),
                Vec3::new(h, h, h),
            ],
            Vec3::X,
        ),
        // -X
        (
            [
                Vec3::new(-h, -h, -h),
                Vec3::new(-h, -h, h),
                Vec3::new(-h, h, h),
                Vec3::new(-h, h, -h),
            ],
            Vec3::NEG_X,
        ),
        // +Y
        (
            [
                Vec3::new(-h, h, h),
                Vec3::new(h, h, h),
                Vec3::new(h, h, -h),
                Vec3::new(-h, h, -h),
            ],
            Vec3::Y,
        ),
        // -Y
        (
            [
                Vec3::new(-h, -h, -h),
                Vec3::new(h, -h, -h),
                Vec3::new(h, -h, h),
                Vec3::new(-h, -h, h),
            ],
            Vec3::NEG_Y,
        ),
    ];

    for (q, n) in faces {
        push_tri(verts, inds, q[0], q[1], q[2], n);
        push_tri(verts, inds, q[0], q[2], q[3], n);
    }

    MeshRange {
        index_offset,
        index_count: inds.len() as u32 - index_offset,
    }
}

/// Faceted origami icosphere (radius 1.0, 80 flat-shaded triangles for crisp Japanese paper aesthetic).
fn append_icosphere(verts: &mut Vec<Vertex>, inds: &mut Vec<u32>) -> MeshRange {
    let index_offset = inds.len() as u32;
    let t = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let raw_v = [
        Vec3::new(-1.0, t, 0.0),
        Vec3::new(1.0, t, 0.0),
        Vec3::new(-1.0, -t, 0.0),
        Vec3::new(1.0, -t, 0.0),
        Vec3::new(0.0, -1.0, t),
        Vec3::new(0.0, 1.0, t),
        Vec3::new(0.0, -1.0, -t),
        Vec3::new(0.0, 1.0, -t),
        Vec3::new(t, 0.0, -1.0),
        Vec3::new(t, 0.0, 1.0),
        Vec3::new(-t, 0.0, -1.0),
        Vec3::new(-t, 0.0, 1.0),
    ]
    .map(|v| v.normalize());

    let raw_tris: [[usize; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];

    // 1 level subdivision -> 80 triangles with crisp paper-fold facet normals
    for [i0, i1, i2] in raw_tris {
        let a = raw_v[i0];
        let b = raw_v[i1];
        let c = raw_v[i2];
        let ab = (a + b).normalize();
        let bc = (b + c).normalize();
        let ca = (c + a).normalize();
        for (p0, p1, p2) in [(a, ab, ca), (b, bc, ab), (c, ca, bc), (ab, bc, ca)] {
            let n = (p1 - p0).cross(p2 - p0).normalize();
            push_tri(verts, inds, p0, p1, p2, n);
        }
    }

    MeshRange {
        index_offset,
        index_count: inds.len() as u32 - index_offset,
    }
}

/// Unit cylinder (radius 1.0, height 1.0 centered at Y=0: -0.5 .. +0.5).
fn append_cylinder(verts: &mut Vec<Vertex>, inds: &mut Vec<u32>, segs: usize) -> MeshRange {
    let index_offset = inds.len() as u32;
    let h = 0.5;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let b0 = Vec3::new(c0, -h, s0);
        let b1 = Vec3::new(c1, -h, s1);
        let t0 = Vec3::new(c0, h, s0);
        let t1 = Vec3::new(c1, h, s1);

        let mid_n = Vec3::new(c0 + c1, 0.0, s0 + s1).normalize();
        // Side quad (CCW outward)
        push_tri(verts, inds, b0, t0, t1, mid_n);
        push_tri(verts, inds, b0, t1, b1, mid_n);
        // Top cap (+Y)
        push_tri(verts, inds, Vec3::new(0.0, h, 0.0), t1, t0, Vec3::Y);
        // Bottom cap (-Y)
        push_tri(verts, inds, Vec3::new(0.0, -h, 0.0), b0, b1, Vec3::NEG_Y);
    }
    MeshRange {
        index_offset,
        index_count: inds.len() as u32 - index_offset,
    }
}

/// Unit cone (base radius 1.0 at Y=-0.5, tip at Y=+0.5).
fn append_cone(verts: &mut Vec<Vertex>, inds: &mut Vec<u32>, segs: usize) -> MeshRange {
    let index_offset = inds.len() as u32;
    let h = 0.5;
    let tip = Vec3::new(0.0, h, 0.0);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let b0 = Vec3::new(a0.cos(), -h, a0.sin());
        let b1 = Vec3::new(a1.cos(), -h, a1.sin());
        let side_n = (tip - b0).cross(b1 - b0).normalize();
        push_tri(verts, inds, b0, tip, b1, side_n);
        push_tri(verts, inds, Vec3::new(0.0, -h, 0.0), b0, b1, Vec3::NEG_Y);
    }
    MeshRange {
        index_offset,
        index_count: inds.len() as u32 - index_offset,
    }
}

/// Torus lying in XZ plane (major radius `major_r`, tube radius `minor_r`).
fn append_torus(
    verts: &mut Vec<Vertex>,
    inds: &mut Vec<u32>,
    major_segs: usize,
    minor_segs: usize,
    major_r: f32,
    minor_r: f32,
) -> MeshRange {
    let index_offset = inds.len() as u32;
    let point = |u: f32, v: f32| -> (Vec3, Vec3) {
        let cu = u.cos();
        let su = u.sin();
        let cv = v.cos();
        let sv = v.sin();
        let r = major_r + minor_r * cv;
        let p = Vec3::new(r * cu, minor_r * sv, r * su);
        let n = Vec3::new(cv * cu, sv, cv * su).normalize();
        (p, n)
    };

    for i in 0..major_segs {
        let u0 = (i as f32 / major_segs as f32) * TAU;
        let u1 = ((i + 1) as f32 / major_segs as f32) * TAU;
        for j in 0..minor_segs {
            let v0 = (j as f32 / minor_segs as f32) * TAU;
            let v1 = ((j + 1) as f32 / minor_segs as f32) * TAU;
            let (p00, n00) = point(u0, v0);
            let (p10, n10) = point(u1, v0);
            let (p11, n11) = point(u1, v1);
            let (p01, n01) = point(u0, v1);
            let fn0 = (n00 + n10 + n11).normalize();
            let fn1 = (n00 + n11 + n01).normalize();
            push_tri(verts, inds, p00, p11, p10, fn0);
            push_tri(verts, inds, p00, p01, p11, fn1);
        }
    }
    let _ = PI;
    MeshRange {
        index_offset,
        index_count: inds.len() as u32 - index_offset,
    }
}
