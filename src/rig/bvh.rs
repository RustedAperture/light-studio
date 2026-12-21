use glam::Vec3;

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
