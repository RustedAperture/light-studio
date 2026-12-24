use glam::Vec3;
use std::io::BufRead;

#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub index: usize,
}
type Triangle = [Vertex; 3];
type Record = [f32; 4];

fn bounds(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    })
}

#[derive(Clone, Copy)]
struct Bin {
    lo: Vec3,
    hi: Vec3,
    count: usize,
}

impl Bin {
    const EMPTY: Self = Self {
        lo: Vec3::INFINITY,
        hi: Vec3::NEG_INFINITY,
        count: 0,
    };

    fn include(&mut self, other: Self) {
        self.lo = self.lo.min(other.lo);
        self.hi = self.hi.max(other.hi);
        self.count += other.count;
    }

    fn cost(self) -> f32 {
        let d = self.hi - self.lo;
        (d.x * d.y + d.x * d.z + d.y * d.z) * self.count as f32
    }
}

// Binned surface-area heuristic. The common factors in triangle centroids
// and box areas cancel when ranking cuts.
fn split(tris: &mut [Triangle], extent: Vec3) -> usize {
    const N: usize = 12;
    let center = |t: &Triangle| t[0].pos + t[1].pos + t[2].pos;
    let (lo, hi) = bounds(tris.iter().map(center));
    let scale = N as f32 / (hi - lo).max(Vec3::splat(N as f32 * f32::MIN_POSITIVE));
    let bin = |c: Vec3, axis: usize| (((c[axis] - lo[axis]) * scale[axis]) as usize).min(N - 1);
    let mut bins = [[Bin::EMPTY; N]; 3];
    for t in tris.iter() {
        let c = center(t);
        let (lo, hi) = bounds(t.iter().map(|v| v.pos));
        for (axis, row) in bins.iter_mut().enumerate() {
            row[bin(c, axis)].include(Bin { lo, hi, count: 1 });
        }
    }
    // Keep pathological inputs from producing deep chains during build and pose refits.
    let minimum = tris.len().div_ceil(16);
    let mut best = f32::INFINITY;
    let mut cut = None;
    for (axis, row) in bins.iter().enumerate() {
        let mut right = [Bin::EMPTY; N];
        right[N - 1] = row[N - 1];
        for i in (1..N - 1).rev() {
            right[i] = right[i + 1];
            right[i].include(row[i]);
        }
        let mut left = Bin::EMPTY;
        for i in 1..N {
            left.include(row[i - 1]);
            if left.count < minimum || right[i].count < minimum {
                continue;
            }
            let cost = left.cost() + right[i].cost();
            if cost < best {
                best = cost;
                cut = Some((axis, i));
            }
        }
    }
    if let Some((axis, boundary)) = cut {
        let mut mid = 0;
        for i in 0..tris.len() {
            if bin(center(&tris[i]), axis) < boundary {
                tris.swap(i, mid);
                mid += 1;
            }
        }
        return mid;
    }
    let axis = extent.max_position();
    let mid = tris.len() / 2;
    tris.select_nth_unstable_by(mid, |a, b| center(a)[axis].total_cmp(&center(b)[axis]));
    mid
}

// Escape indices point past each subtree in the combined GPU buffer.
pub fn build(tris: &mut [Triangle], offset: usize, out: &mut Vec<Record>) {
    let (lo, hi) = bounds(tris.iter().flatten().map(|v| v.pos));
    let start = out.len();
    let leaf_count = if tris.len() <= 4 { tris.len() } else { 0 };
    out.push(lo.extend(0.).to_array());
    out.push(hi.extend(leaf_count as f32).to_array());
    if leaf_count > 0 {
        for v in tris.iter().flatten() {
            out.push(v.pos.extend(v.index as f32).to_array());
            out.push(v.normal.extend(0.).to_array());
        }
    } else {
        let mid = split(tris, hi - lo);
        let (left, right) = tris.split_at_mut(mid);
        build(left, offset, out);
        build(right, offset, out);
    }
    out[start][3] = (offset + out.len()) as f32;
}

pub fn hit_static(
    rest: &[Record],
    offset: usize,
    angles: Vec3,
    origin: Vec3,
    dir: Vec3,
) -> Option<f32> {
    let inverse = super::static_transform(rest, offset, angles).inverse();
    let origin = inverse.transform_point3(origin);
    let dir = inverse.transform_vector3(dir);
    hit_mesh(rest, offset, origin, dir)
}

pub fn hit_mesh(rest: &[Record], offset: usize, origin: Vec3, dir: Vec3) -> Option<f32> {
    let mut best = f32::INFINITY;
    let mut i = 0;
    let point = |i: usize| Vec3::from_slice(&rest[i]);
    while i < rest.len() {
        let lo = point(i) - origin;
        let hi = point(i + 1) - origin;
        let mut near = 0_f32;
        let mut far = best;
        for axis in 0..3 {
            if dir[axis].abs() < 1e-8 {
                if lo[axis] > 0. || hi[axis] < 0. {
                    far = -1.;
                }
            } else {
                let a = lo[axis] / dir[axis];
                let b = hi[axis] / dir[axis];
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        if far < near {
            i = rest[i][3] as usize - offset;
            continue;
        }
        let count = rest[i + 1][3] as usize;
        i += 2;
        for _ in 0..count {
            let a = point(i);
            let u = point(i + 2) - a;
            let v = point(i + 4) - a;
            i += 6;
            let h = dir.cross(v);
            let det = u.dot(h);
            if det.abs() < 1e-10 {
                continue;
            }
            let delta = origin - a;
            let x = delta.dot(h) / det;
            let q = delta.cross(u);
            let y = dir.dot(q) / det;
            let t = v.dot(q) / det;
            if x >= 0. && y >= 0. && x + y <= 1. && t > 0. {
                best = best.min(t);
            }
        }
    }
    best.is_finite().then_some(best)
}

pub fn load(reader: &mut impl BufRead, offset: usize) -> Result<Vec<Record>, String> {
    load_obj(reader, offset, true)
}

pub fn load_obj(
    reader: &mut impl BufRead,
    offset: usize,
    is_mannequin: bool,
) -> Result<Vec<Record>, String> {
    let (models, _) =
        tobj::load_obj_buf(reader, &tobj::GPU_LOAD_OPTIONS, |_| Ok(Default::default()))
            .map_err(|e| e.to_string())?;
    let mut triangles = Vec::new();
    // The 3ds Max exports can include a backdrop many times the size of the figure.
    let mannequin = |m: &tobj::Model| m.name.to_ascii_lowercase().contains("mannequin");
    if is_mannequin && !models.iter().any(mannequin) && models.len() > 1 {
        return Err("Missing mannequin mesh".into());
    }
    let is_named = is_mannequin && models.len() > 1;
    for model in models.into_iter().filter(|m| !is_named || mannequin(m)) {
        let mesh = model.mesh;
        if triangles.len() + mesh.indices.len() / 3 > 500_000 {
            return Err("Over 500,000 triangles".into());
        }
        for face in mesh.indices.as_chunks::<3>().0 {
            let mut tri = [Vertex {
                pos: Vec3::ZERO,
                normal: Vec3::ZERO,
                index: 0,
            }; 3];
            for (v, &index) in tri.iter_mut().zip(face) {
                let i = index as usize * 3;
                v.pos = Vec3::from_slice(mesh.positions.get(i..i + 3).ok_or("Invalid vertex")?);
                if !v.pos.is_finite() {
                    return Err("Invalid coordinates".into());
                }
                if let Some(n) = mesh.normals.get(i..i + 3) {
                    v.normal = Vec3::from_slice(n).normalize_or_zero();
                }
            }
            let [a, b, c] = tri.map(|v| v.pos);
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            for v in &mut tri {
                if v.normal == Vec3::ZERO {
                    v.normal = normal;
                }
            }
            triangles.push(tri);
        }
    }
    static_records(triangles, offset, is_mannequin)
}

pub(super) fn static_records(
    mut triangles: Vec<Triangle>,
    offset: usize,
    is_mannequin: bool,
) -> Result<Vec<Record>, String> {
    if triangles.is_empty() {
        return Err("No usable triangles".into());
    }
    let (lo, hi) = bounds(triangles.iter().flatten().map(|v| v.pos));
    let z_up = is_mannequin && hi.z - lo.z > hi.y - lo.y;
    let orient = |p: Vec3| if z_up { Vec3::new(p.x, p.z, -p.y) } else { p };
    let center = (hi + lo) * 0.5;
    let height = orient(hi - lo).y;
    if !height.is_finite() || height <= 0. || !center.is_finite() {
        return Err("Invalid height".into());
    }
    for v in triangles.iter_mut().flatten() {
        v.pos = orient(v.pos - center) * (2.12 / height) + Vec3::Y * 1.06;
        v.normal = orient(v.normal);
        if !v.pos.is_finite() {
            return Err("Invalid scale".into());
        }
    }
    let mut records = Vec::new();
    build(&mut triangles, offset, &mut records);
    Ok(records)
}

#[test]
fn obj_axis_scale_and_escape_indices() {
    for top in ["0 3 0", "0 0 3"] {
        let src = format!("v -1 0 0\nv 1 0 0\nv {top}\n{}", "f 1 2 3\n".repeat(5));
        let r = load(&mut src.as_bytes(), 100).unwrap();
        assert_eq!(r[0][1], 0.);
        assert_eq!(r[1][1], 2.12);
        assert_eq!(r[0][3], (100 + r.len()) as f32);
        let right = r[2][3] as usize - 100;
        assert_eq!(r[right][3], r[0][3]);
        assert_eq!(r[3][3] + r[right + 1][3], 5.);
    }
}
#[test]
fn rigid_rotation_refits_bounds_normals_and_keeps_each_instance_grounded() {
    let mesh = format!("v -1 0 0\nv 1 0 0\nv 0 3 0\n{}", "f 1 2 3\n".repeat(5));
    let rest = load(&mut mesh.as_bytes(), 100).unwrap();
    let side = super::rotate_static(&rest, 100, Vec3::Y * 90.);
    let flat = super::rotate_static(&rest, 100, Vec3::X * 90.);
    assert_eq!(side[0][3], rest[0][3]);
    assert!(side[1][0].abs() < 1e-5 && side[1][2] > 0.6);
    assert!(side[7][0] > 0.99);
    assert_eq!(flat[0][1], 0.);
    assert!(flat[1][1] < 1e-5 && flat[1][2] > 1.);
    assert_eq!(rest[1][1], 2.12);
    let pick = |angles, x, y| hit_static(&rest, 100, angles, Vec3::new(x, y, 3.), Vec3::NEG_Z);
    let tilt = Vec3::Z * 90.;
    assert!(pick(Vec3::ZERO, 0., 1.8).is_some());
    assert!(pick(tilt, 0., 1.8).is_none());
    assert!(pick(tilt, -0.9, 0.7).is_some());
}
#[test]
fn obj_invalid_geometry() {
    for src in ["", "v 0 0 0\nf 1 1 1", "v 0 0 0\nf 1 2 3"] {
        assert!(load(&mut src.as_bytes(), 0).is_err());
    }
}

#[test]
fn obj_mannequin_bounds_exclude_backdrop() {
    let src = b"o Shape002
v -100 0 0
v 100 0 0
v 0 50 0
f 1 2 3
o Mannequin_male
v 10 0 0
v 11 0 0
v 10 2 0
f 4 5 6
";
    let records = load(&mut &src[..], 0).unwrap();
    assert_eq!(records[1], [0.53, 2.12, 0., 1.]);
}

#[test]
fn separated_clusters_keep_hits_on_both_sides_of_the_split() {
    let mut tris = Vec::new();
    for (index, x) in [20., 0., 1., 2., 3., 4., 5., 21.].into_iter().enumerate() {
        tris.push([Vec3::ZERO, Vec3::X, Vec3::Y].map(|p| Vertex {
            pos: p + Vec3::X * x,
            normal: Vec3::Z,
            index,
        }));
    }
    let mut records = Vec::new();
    build(&mut tris, 100, &mut records);
    let right = records[2][3] as usize - 100;
    assert_eq!(records[right + 1][3], 2.);
    for (x, distance) in [(0.25, Some(2.)), (12., None), (21.25, Some(2.))] {
        assert_eq!(
            hit_mesh(&records, 100, Vec3::new(x, 0.25, 2.), Vec3::NEG_Z),
            distance
        );
    }
}
