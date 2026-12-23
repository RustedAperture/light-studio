use super::*;
use emath::{Pos2, Rect, vec2};
use glam::Vec2;
use gpui::component::menu::PopupMenu;
use room::{Opening, Room};

pub struct Detail {
    pub index: usize,
    pub is_door: bool,
    selected: Option<usize>,
    preview: Option<(Opening, bool)>,
}
pub struct OpeningDrag {
    origin: Pos2,
    anchor: Vec2,
    corner: Option<Vec2>,
    id: Option<usize>,
}
struct Face {
    rect: Rect,
    size: Vec2,
    scale: f32,
}
impl Face {
    fn new(screen: Rect, r: &Room, index: usize) -> Self {
        let wall = &r.walls[index];
        let size = Vec2::new(wall.start.distance(wall.end), r.wall_height);
        // Keep opening handles below the Builder panel, including the door controls.
        let top = screen.top() + 184.;
        let bottom = screen.bottom() - 48.;
        let height = (bottom - top).max(1.).min(screen.height() * 0.64);
        let scale = ((screen.width() - 124.).max(100.) / size.x).min(height / size.y);
        let extent = vec2(size.x, size.y) * scale;
        let y = (screen.center().y + 25.).max(top + extent.y * 0.5);
        let rect = Rect::from_center_size(emath::pos2(screen.center().x, y), extent);
        Self { rect, size, scale }
    }
    fn local(&self, p: Pos2) -> Vec2 {
        Vec2::new(p.x - self.rect.left(), self.rect.bottom() - p.y) / self.scale
    }
    fn bounds(&self, o: Opening) -> Rect {
        let point = |q: Vec2| {
            self.rect.left_bottom() + vec2(q.x * self.rect.width(), -q.y * self.rect.height())
        };
        Rect::from_two_pos(point(o.min), point(o.max))
    }
    fn hit(&self, openings: &[Opening], p: Pos2) -> Option<OpeningDrag> {
        for (j, &o) in openings.iter().enumerate() {
            let b = self.bounds(o);
            for corner in corners(b) {
                if p.distance(corner) < 10. {
                    return Some(OpeningDrag {
                        origin: p,
                        id: Some(j),
                        corner: Some(self.local(corner)),
                        anchor: self.local(b.center() + (b.center() - corner)),
                    });
                }
            }
            if b.contains(p) {
                return Some(OpeningDrag {
                    origin: p,
                    id: Some(j),
                    anchor: self.local(p) - o.min * self.size,
                    corner: None,
                });
            }
        }
        None
    }
}
fn corners(b: Rect) -> [Pos2; 4] {
    [
        b.left_bottom(),
        b.left_top(),
        b.right_top(),
        b.right_bottom(),
    ]
}
fn block(b: Rect) -> Div {
    div()
        .absolute()
        .left(px(b.left()))
        .top(px(b.top()))
        .w(px(b.width()))
        .h(px(b.height()))
}
impl Detail {
    pub fn new(index: usize, is_door: bool) -> Self {
        Self {
            index,
            is_door,
            selected: None,
            preview: None,
        }
    }
    pub(super) fn contains(&self, screen: Rect, room: &Room, point: Pos2) -> bool {
        Face::new(screen, room, self.index).rect.contains(point)
    }
    fn candidate(
        &self,
        r: &Room,
        face: &Face,
        p: Pos2,
        drag: Option<&OpeningDrag>,
    ) -> Option<(Opening, bool)> {
        let wall = &r.walls[self.index];
        let q = face.local(p);
        if let Some(d) = drag {
            if p.distance(d.origin) > 2. {
                return Some(r.opening_candidate(
                    self.index,
                    d.id,
                    d.anchor,
                    d.corner,
                    q,
                    self.is_door,
                ));
            }
            if d.id.is_some() {
                return None;
            }
        }
        if !self.is_door || !face.rect.contains(p) || face.hit(&wall.openings, p).is_some() {
            return None;
        }
        wall.standard_door(r.wall_height, r.snap(q).x)
            .map(|o| (o, true))
    }
}
#[derive(Clone, Copy)]
enum WallAction {
    Edit,
    Openings(bool),
    Delete,
}

impl Studio {
    pub(super) fn wall_selector(&self, index: usize, cx: &Context<Self>) -> impl IntoElement {
        let studio = cx.weak_entity();
        controls::selector("Wall actions", format!("Wall {}", index + 1))
            .dropdown_menu(move |menu, _, _| Self::wall_menu(menu, &studio, index))
    }

    pub(super) fn wall_menu(
        mut menu: PopupMenu,
        studio: &gpui::WeakEntity<Self>,
        index: usize,
    ) -> PopupMenu {
        for (label, action) in [
            ("Add windows", WallAction::Openings(false)),
            ("Add doors", WallAction::Openings(true)),
            ("Edit wall", WallAction::Edit),
            ("Delete wall", WallAction::Delete),
        ] {
            if matches!(action, WallAction::Edit) {
                menu = menu.separator();
            }
            let studio = studio.clone();
            menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                let _ = studio.update(cx, |s, cx| {
                    if s.app.tab != Tab::Builder
                        || s.app.s.room.is_outside
                        || s.desk.build.wall != Some(index)
                        || index >= s.app.s.room.walls.len()
                    {
                        return;
                    }
                    let b = &mut s.desk.build;
                    b.start = None;
                    b.paint = None;
                    b.corner = None;
                    b.detail = None;
                    match action {
                        WallAction::Edit => {
                            b.tool = room_tools::Tool::Wall;
                            b.draft = None;
                            s.app.choose(None, false);
                        }
                        WallAction::Openings(is_door) => {
                            b.detail = Some(Detail::new(index, is_door))
                        }
                        WallAction::Delete => s.delete_part(cx),
                    }
                    cx.notify();
                });
            }));
        }
        menu
    }

    pub fn press_opening(&mut self, screen: Rect, p: Pos2, cx: &mut Context<Self>) {
        let d = self.desk.build.detail.as_mut().unwrap();
        let r = &self.app.s.room;
        let face = Face::new(screen, r, d.index);
        let hit = face.hit(&r.walls[d.index].openings, p);
        d.selected = hit.as_ref().and_then(|h| h.id);
        d.preview = d.candidate(r, &face, p, None);
        if hit.is_some() || face.rect.contains(p) {
            self.drag = Some(Drag::Opening(hit.unwrap_or_else(|| OpeningDrag {
                origin: p,
                id: None,
                corner: None,
                anchor: r.snap(face.local(p)).clamp(Vec2::ZERO, face.size),
            })));
        }
        cx.notify();
    }
    pub fn wall_cursor(&mut self, screen: Rect, p: Pos2, cx: &mut Context<Self>) {
        let d = self.desk.build.detail.as_mut().unwrap();
        let drag = match &self.drag {
            Some(Drag::Opening(x)) => Some(x),
            Some(_) => return,
            None => None,
        };
        let r = &self.app.s.room;
        let next = d.candidate(r, &Face::new(screen, r, d.index), p, drag);
        if next != d.preview {
            d.preview = next;
            cx.notify();
        }
    }
    pub fn finish_opening(&mut self, drag: OpeningDrag, cx: &mut Context<Self>) {
        let Some(d) = self.desk.build.detail.as_mut() else {
            return;
        };
        let i = d.index;
        if let Some((opening, true)) = d.preview.take() {
            d.selected = Some(drag.id.unwrap_or(self.app.s.room.walls[i].openings.len()));
            self.app.pane = None;
            self.edit(cx, |a| {
                let holes = &mut a.s.room.walls[i].openings;
                if let Some(j) = drag.id {
                    holes[j] = opening;
                } else {
                    holes.push(opening);
                }
            });
        }
        cx.notify();
    }
    pub fn delete_opening(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.desk.build.detail.as_mut() else {
            return;
        };
        let Some(j) = d.selected.take() else { return };
        let i = d.index;
        self.app.pane = None;
        self.edit(cx, |a| {
            a.s.room.walls[i].openings.remove(j);
        });
    }
    pub fn wall_controls(&self, cx: &mut Context<Self>) -> Div {
        let d = self.desk.build.detail.as_ref().unwrap();
        let i = d.index;
        let buttons = controls::segments(
            "opening",
            [("Windows", !d.is_door), ("Doors", d.is_door)],
            cx,
            move |s, j, cx| {
                s.desk.build.detail = Some(Detail::new(i, j == 1));
                cx.notify();
            },
        );
        let mut body = controls::stack()
            .child(self.wall_selector(i, cx))
            .child(buttons);
        if let Some(j) = d.selected {
            let o = self.app.s.room.walls[i].openings[j];
            if o.is_door {
                body = body.child(
                    action(if o.is_open { "Close door" } else { "Open door" }).on_click(
                        cx.listener(move |s, _, _, cx| {
                            s.edit(cx, |a| a.s.room.walls[i].openings[j].is_open = !o.is_open)
                        }),
                    ),
                );
            }
            body = body.child(
                action(if o.is_door {
                    "Delete door"
                } else {
                    "Delete window"
                })
                .on_click(cx.listener(|s, _, _, cx| s.delete_opening(cx))),
            );
        } else if d.is_door {
            let size = room::DOOR_PANEL * M;
            body = body
                .child(
                    div()
                        .text_size(px(12.))
                        .child(format!("Door · {:.3} × {:.3} m", size.x, size.y)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .child("Click to place or drag to size."),
                );
        } else {
            body = body.child("Drag on the wall to add a window.");
        }
        body.child(
            scene_panel::primary("Done").on_click(cx.listener(|s, _, _, cx| {
                s.desk.build.detail = None;
                cx.notify();
            })),
        )
    }
    pub fn wall_detail(&self, screen: Rect) -> Div {
        let d = self.desk.build.detail.as_ref().unwrap();
        let r = &self.app.s.room;
        let wall = &r.walls[d.index];
        let face = Face::new(screen, r, d.index);
        let mut body = div()
            .absolute()
            .size_full()
            .bg(rgb(0x29292c))
            .child(
                block(face.rect)
                    .bg(rgb(0x93867b))
                    .border_1()
                    .border_color(rgb(0xbeb1a2)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(face.rect.bottom() + 12.))
                    .w_full()
                    .text_center()
                    .child(format!(
                        "Wall {}    ·    {:.2} × {:.2} m",
                        d.index + 1,
                        face.size.x * M,
                        face.size.y * M
                    )),
            );
        for (j, &o) in wall.openings.iter().enumerate() {
            let b = face.bounds(o);
            let size = if o.is_door {
                o.door_panel_size(face.size)
            } else {
                (o.max - o.min) * face.size
            } * M;
            let selected = d.selected == Some(j);
            body = body.child(
                block(b)
                    .flex()
                    .justify_center()
                    .items_center()
                    .bg(rgb(if !o.is_door {
                        0x44677b
                    } else if o.is_open {
                        0x29292c
                    } else {
                        0x473832
                    }))
                    .border_2()
                    .border_color(rgb(if selected { accent() } else { 0xe7ded7 }))
                    .child(
                        div()
                            .rounded(px(4.))
                            .p(px(4.))
                            .bg(rgba(0x212124dd))
                            .child(format!("{:.3} × {:.3} m", size.x, size.y)),
                    ),
            );
            for p in corners(b) {
                body = body.child(
                    block(Rect::from_center_size(p, vec2(10., 10.)))
                        .bg(rgb(accent()))
                        .rounded_full(),
                );
            }
        }
        if let Some((o, valid)) = d.preview {
            body = body.child(
                block(face.bounds(o))
                    .border_2()
                    .border_color(rgb(if valid { accent() } else { 0xf76363 }))
                    .bg(rgba(accent() << 8 | 0x27)),
            );
        }
        body
    }
}

#[test]
fn move_and_resize_openings_preserve_panes_and_door_bases() {
    let mut r = Room::default();
    r.is_snapping = false;
    r.wall_height = 3.;
    r.walls.push(room::Wall {
        start: Vec2::ZERO,
        end: Vec2::X * 5.,
        openings: vec![],
        colours: [[0.5; 3]; 2],
    });
    let door = r.walls[0].standard_door(3., 1.).unwrap();
    r.walls[0].openings.push(door);
    let (window, ok) =
        r.opening_candidate(0, None, Vec2::new(3., 1.), None, Vec2::new(4., 2.), false);
    assert!(ok);
    r.walls[0].openings.push(window);
    let (overlap, ok) =
        r.opening_candidate(0, Some(1), Vec2::ZERO, None, Vec2::new(0.75, 1.), false);
    assert!(!ok);
    assert_eq!(overlap.pane, room::glass());
    let (resized, ok) = r.opening_candidate(
        0,
        Some(0),
        door.max * Vec2::new(5., 3.),
        Some(Vec2::ZERO),
        Vec2::new(0.25, 1.),
        true,
    );
    assert!(ok);
    assert_eq!(resized.min.y, 0.);
    assert_eq!(resized.max.y, door.max.y);
}
