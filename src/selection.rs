use crate::{App, lighting::AimTarget};
use emath::{Pos2, Rect};
pub fn segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.))
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Item {
    Figure(usize),
    Shape(usize),
}

fn select(list: &mut Vec<Item>, item: Option<Item>, is_multi: bool) {
    if !is_multi || item.is_none() {
        list.clear()
    }
    if let Some(item) = item {
        if let Some(i) = list.iter().position(|v| *v == item) {
            list.remove(i);
        } else {
            list.push(item)
        }
    }
}
impl App {
    pub fn figure_pivot(&self, f: &crate::scene::Mannequin) -> glam::Vec3 {
        if let Some((_, id @ crate::scene::Figure::Static(base))) =
            self.r.models.iter().find(|(name, _)| name == &f.model)
            && let Some(mesh) = self.r.static_meshes.get(id)
        {
            let transform = crate::rig::static_transform(mesh, *base as usize, f.pose().angles[0]);
            return f.position + transform.transform_point3(glam::Vec3::Y * 1.06) * f.scale;
        }
        f.center()
    }

    pub fn orbit_selection(&self) -> glam::Vec3 {
        if let Some(center) = self.editors[self.s.is_study as usize].selected_center() {
            return center;
        }
        if let Some(f) = self.s.figures.get(self.selected)
            && self.s.is_figure_visible
            && f.is_visible
            && !self.selection.is_empty()
        {
            return self.figure_pivot(f);
        }
        glam::Vec3::Y
    }

    pub fn choose(&mut self, item: Option<Item>, is_multi: bool) {
        select(&mut self.selection, item, is_multi);
        let ed = &mut self.editors[self.s.is_study as usize];
        ed.is_floor_selected = false;
        ed.objects.selected = match self.selection.last() {
            Some(Item::Shape(i)) => Some(*i),
            Some(Item::Figure(i)) => {
                self.selected = *i;
                None
            }
            None => None,
        };
        self.selection_changed();
    }

    pub fn pick_object(&mut self, view: Rect, p: Pos2) -> Option<Item> {
        self.pick_object_before(view, p, f32::INFINITY)
    }

    pub fn pick_object_before(&mut self, view: Rect, p: Pos2, mut best: f32) -> Option<Item> {
        let camera = self.s.camera;
        let (origin, dir) = camera.ray(view, p);
        let mut hit = None;
        for (i, s) in self.editors[self.s.is_study as usize]
            .shapes()
            .iter()
            .enumerate()
        {
            if s.is_visible
                && let Some(t) = s.hit(origin, dir)
                && t < best
            {
                best = t;
                hit = Some(Item::Shape(i));
            }
        }
        for (i, f) in self
            .s
            .figures
            .iter()
            .enumerate()
            .filter(|(_, f)| self.s.is_figure_visible && f.is_visible)
        {
            if let Some(rig) = self.r.rig_for(&f.model) {
                rig.restore(f.pose());
                let positions = rig.joint_positions();
                for (j, parent) in rig.segments() {
                    let point = |k| camera.project(view, f.position + positions[k] * f.scale);
                    if let (Some((a, scale)), Some((b, _))) = (point(j), point(parent)) {
                        let t = (f.position + positions[j] * f.scale - origin).dot(dir);
                        if t < best
                            && segment(p, a, b)
                                < (scale * f.scale * if j <= 2 { 0.16 } else { 0.075 }).max(6.)
                        {
                            best = t;
                            hit = Some(Item::Figure(i));
                        }
                    }
                }
            } else if let Some((_, id @ crate::scene::Figure::Static(base))) =
                self.r.models.iter().find(|(name, _)| name == &f.model)
                && let Some(mesh) = self.r.static_meshes.get(id)
                && let Some(t) = crate::rig::bvh::hit_static(
                    mesh,
                    *base as usize,
                    f.pose().angles[0],
                    (origin - f.position) / f.scale,
                    dir,
                )
                && t * f.scale < best
            {
                best = t * f.scale;
                hit = Some(Item::Figure(i));
            }
        }
        hit
    }

    pub fn remove_selected(&mut self) {
        let mut items = std::mem::take(&mut self.selection);
        // Remove higher indices first so remaining selections and light targets stay valid.
        items.sort_unstable();
        for item in items.into_iter().rev() {
            let target = match item {
                Item::Shape(index) => {
                    self.editors[self.s.is_study as usize]
                        .objects
                        .items
                        .remove(index);
                    AimTarget::Shape {
                        index,
                        is_study: self.s.is_study,
                    }
                }
                Item::Figure(i) => {
                    self.s.figures.remove(i);
                    AimTarget::Mannequin(i)
                }
            };
            self.s.lighting.target_removed(target);
        }
        if self.s.figures.is_empty() {
            self.s.is_figure_visible = false;
        }
        self.selected = self.selected.min(self.s.figures.len().saturating_sub(1));
        self.choose(None, false);
    }
}
#[test]
fn ctrl_click_toggles_items_and_void_clears_all() {
    let mut list = vec![Item::Figure(0)];
    select(&mut list, Some(Item::Shape(1)), true);
    assert_eq!(list.len(), 2);
    select(&mut list, Some(Item::Figure(0)), true);
    assert_eq!(list, [Item::Shape(1)]);
    select(&mut list, None, true);
    assert!(list.is_empty());
}
