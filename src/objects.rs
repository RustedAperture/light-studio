use crate::shapes::{Kind, STUDY, Shape};
#[derive(Default, Clone)]
pub(crate) struct Objects {
    pub(crate) items: Vec<Shape>,
    pub(crate) selected: Option<usize>,
}

#[derive(Default, Clone)]
pub struct Editor {
    pub(crate) is_floor_selected: bool,
    pub(crate) objects: Objects,
}

impl Editor {
    pub fn study() -> Self {
        Self::from_shapes(STUDY.to_vec())
    }
    pub fn from_shapes(items: Vec<Shape>) -> Self {
        Self {
            objects: Objects {
                items,
                selected: None,
            },
            ..Default::default()
        }
    }
    pub fn selected_plane(&mut self) -> Option<&mut Shape> {
        self.objects
            .items
            .get_mut(self.objects.selected?)
            .filter(|s| s.kind == Kind::Plane)
    }
    pub fn selected_center(&self) -> Option<glam::Vec3> {
        self.objects.selected.map(|i| self.objects.items[i].center)
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.objects.items
    }
    pub fn add(&mut self, kind: Kind, at: Option<glam::Vec2>) {
        let i = self.objects.items.len();
        let mut shape = Shape::new(kind, i);
        if let Some(at) = at {
            shape.center.x = at.x;
            shape.center.z = at.y;
            shape.constrain();
        } else {
            while self
                .shapes()
                .iter()
                .any(|s| s.center.distance(shape.center) < 0.1)
            {
                shape.center.y += shape.size.y;
            }
        }
        self.objects.items.push(shape);
        self.objects.selected = Some(i);
    }
}
