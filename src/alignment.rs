use emath::{Pos2, Rect, vec2};
pub(crate) fn snapped(rect: Rect, screen: Rect, others: impl Iterator<Item = Rect>) -> Pos2 {
    let mut shift = vec2(13., 13.);
    for other in others.filter(|r| r.expand(21.).intersects(rect)) {
        for axis in 0..2 {
            for d in [
                other.min[axis] - rect.min[axis],
                other.max[axis] - rect.max[axis],
                other.min[axis] - rect.max[axis] - 8.,
                other.max[axis] - rect.min[axis] + 8.,
            ] {
                if d.abs() <= 12. && d.abs() < shift[axis].abs() {
                    shift[axis] = d;
                }
            }
        }
    }
    let inset = screen.shrink(8.);
    for i in 0..2 {
        for d in [inset.min[i] - rect.min[i], inset.max[i] - rect.max[i]] {
            if d.abs() <= 12. && d.abs() < shift[i].abs() {
                shift[i] = d;
            }
        }
        if shift[i] > 12. {
            shift[i] = 0.;
        }
    }
    rect.min + shift
}
