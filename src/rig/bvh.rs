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
        let axis = (hi - lo).max_position();
        let mid = tris.len() / 2;
        let center = |t: &Triangle| t[0].pos[axis] + t[1].pos[axis] + t[2].pos[axis];
        tris.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
        let (left, right) = tris.split_at_mut(mid);
        build(left, offset, out);
        build(right, offset, out);
    }
    out[start][3] = (offset + out.len()) as f32;
}

pub fn load(reader: &mut impl BufRead, offset: usize) -> Result<Vec<Record>, String> {
    let (models, _) =
        tobj::load_obj_buf(reader, &tobj::GPU_LOAD_OPTIONS, |_| Ok(Default::default()))
            .map_err(|e| e.to_string())?;
    let mut triangles = Vec::new();
    // The 3ds Max exports can include a backdrop many times the size of the figure.
    let mannequin = |m: &tobj::Model| m.name.to_ascii_lowercase().contains("mannequin");
    if !models.iter().any(mannequin) && models.len() > 1 {
        return Err("Missing mannequin mesh".into());
    }
    let is_named = models.len() > 1;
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
    if triangles.is_empty() {
        return Err("No usable triangles".into());
    }
    let (lo, hi) = bounds(triangles.iter().flatten().map(|v| v.pos));
    let z_up = hi.z - lo.z > hi.y - lo.y;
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
