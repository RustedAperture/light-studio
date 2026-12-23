use emath::{Pos2, Rect, vec2};
pub(crate) fn snapped(rect: Rect, screen: Rect, others: impl Iterator<Item = Rect>) -> Pos2 {
    rect.min + snap_shift(rect, screen, others, [0, 0])
}

pub(crate) fn snap_shift(
    rect: Rect,
    screen: Rect,
    others: impl Iterator<Item = Rect>,
    edges: [i8; 2],
) -> emath::Vec2 {
    let mut shift = vec2(13., 13.);
    let mut consider = |axis: usize, side: i8, distance: f32| {
        if (edges[axis] == 0 || edges[axis] == side)
            && distance.abs() <= 12.
            && distance.abs() < shift[axis].abs()
        {
            shift[axis] = distance;
        }
    };
    for other in others.filter(|r| r.expand(21.).intersects(rect)) {
        for i in 0..2 {
            consider(i, -1, other.min[i] - rect.min[i]);
            consider(i, 1, other.max[i] - rect.max[i]);
            consider(i, 1, other.min[i] - rect.max[i] - 8.);
            consider(i, -1, other.max[i] - rect.min[i] + 8.);
        }
    }
    let inset = screen.shrink(8.);
    for i in 0..2 {
        consider(i, -1, inset.min[i] - rect.min[i]);
        consider(i, 1, inset.max[i] - rect.max[i]);
    }
    for i in 0..2 {
        if shift[i] > 12. {
            shift[i] = 0.;
        }
    }
    shift
}

#[test]
fn resize_ignores_the_aligned_fixed_edge() {
    use emath::pos2;
    let peer = Rect::from_min_size(pos2(20., 120.), vec2(360., 90.));
    for (x, edge, expected) in [(32., -1, -12.), (33., -1, 0.), (20., 1, -8.)] {
        let rect = Rect::from_min_max(
            pos2(x, 10.),
            pos2(if edge == -1 { 380. } else { 388. }, 112.),
        );
        assert_eq!(
            snap_shift(rect, Rect::EVERYTHING, [peer].into_iter(), [edge, 0]).x,
            expected
        );
    }
}
