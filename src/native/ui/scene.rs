use super::*;
use Field::*;
use controls::{check, stack};
use glam::Vec3;
use layout::Panel;

pub fn builder_camera(scene: &Scene) -> camera::Camera {
    let c = room::centroid(&scene.room.outline);
    let pivot = Vec3::new(c.x, scene.room.wall_height.min(4.) * 0.4, c.y);
    let radius = scene
        .room
        .outline
        .iter()
        .map(|p| p.distance(c))
        .fold(3., f32::max);
    let mut camera = camera::Camera {
        is_ortho: true,
        height: (radius * 2.45).min(16.),
        yaw: -0.78,
        pitch: -0.62,
        orbit_point: Some(pivot),
        ..Default::default()
    };
    camera.position = pivot - camera.forward() * (radius + 8.);
    camera
}
pub fn item_name(a: &App, item: Item) -> String {
    match item {
        Item::Figure(i) => format!("{} {}", a.s.figures[i].model, i + 1),
        Item::Shape(i) => format!(
            "{} {}",
            match a.editor().shapes()[i].kind {
                Kind::Block => "Box",
                Kind::Sphere => "Sphere",
                Kind::Plane => "2D plane",
                Kind::Cylinder => "Cylinder",
            },
            i + 1
        ),
    }
}
impl App {
    pub fn edit_pose(&mut self, apply: impl FnOnce(&mut rig::Rig)) {
        let Some(&Item::Figure(i)) = self.selection.last() else {
            return;
        };
        let f = &mut self.s.figures[i];
        if let Some(r) = self.r.rig_for(&f.model) {
            r.restore(f.pose());
            apply(r);
            *f.pose_mut() = r.pose();
            f.constrain_ground(Some(r));
        }
    }
    fn add_object(&mut self, name: &str, kind: Option<Kind>, at: Option<glam::Vec2>) {
        let item = if let Some(kind) = kind {
            let i = self.editor().shapes().len();
            self.editor_mut().add(kind, at);
            Item::Shape(i)
        } else {
            if self.s.figures.len() >= self.r.capacity {
                return;
            }
            let mut f = Mannequin::new(name);
            if let Some(p) = at {
                f.position.x = p.x;
                f.position.z = p.y;
            }
            while at.is_none()
                && self
                    .s
                    .figures
                    .iter()
                    .any(|other| other.position.distance(f.position) < 0.6)
            {
                f.position.x += 0.8;
            }
            f.constrain_ground(self.r.rig_for(name));
            self.s.is_figure_visible = true;
            self.s.figures.push(f);
            Item::Figure(self.s.figures.len() - 1)
        };
        self.choose(Some(item), false);
    }
}
pub(super) fn primary(name: &'static str) -> Button {
    Button::new(name)
        .primary()
        .xsmall()
        .label(name)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .h(px(26.))
        .w_full()
}
impl Studio {
    fn add_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let button = icon_button("plus", "Add object", false);
        let studio = cx.weak_entity();
        button.dropdown_menu(move |menu, _, cx| Self::object_choices(menu, &studio, None, cx))
    }
    pub fn object_choices(
        mut menu: gpui::component::menu::PopupMenu,
        studio: &gpui::WeakEntity<Self>,
        at: Option<glam::Vec2>,
        cx: &gpui::App,
    ) -> gpui::component::menu::PopupMenu {
        let Some(entity) = studio.upgrade() else {
            return menu;
        };
        let app = &entity.read(cx).app;
        let choices = [
            ("Box", Some(Kind::Block)),
            ("Sphere", Some(Kind::Sphere)),
            ("Cylinder", Some(Kind::Cylinder)),
            ("2D plane", Some(Kind::Plane)),
            ("BodyChan", None),
            ("BodyKun", None),
        ];
        for (name, kind) in choices {
            let studio = studio.clone();
            menu = menu.item(
                PopupMenuItem::new(name)
                    .disabled(kind.is_none() && app.s.figures.len() >= app.r.capacity)
                    .on_click(move |_, _, cx| {
                        let _ = studio.update(cx, |s, cx| {
                            s.desk.build = Default::default();
                            s.edit(cx, |a| a.add_object(name, kind, at));
                        });
                    }),
            );
        }
        menu
    }
    pub(super) fn pane_list(&self, mut body: Div, cx: &mut Context<Self>) -> Div {
        for (n, (id, opening)) in self.app.s.room.panes().enumerate() {
            if n == 0 {
                body = body.child(heading("Window panes"));
            }
            body = body.child(
                row()
                    .child(
                        choice(
                            ("pane", n),
                            format!("Window {}", n + 1),
                            self.app.pane == Some(id),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.switch_tab(Tab::Materials, cx);
                            s.app.choose(None, false);
                            s.app.pane = Some(id);
                            cx.notify();
                        })),
                    )
                    .child(controls::colour_dot(opening.pane.color)),
            );
        }
        body
    }
    pub fn object_list(&self, key: Panel, cx: &mut Context<Self>) -> Div {
        let a = &self.app;
        let mut body = stack();
        if key == Panel::Scene {
            body = body.child(
                primary("Build room")
                    .on_click(cx.listener(|s, _, _, cx| s.switch_tab(Tab::Builder, cx))),
            );
        }
        let mut list = stack()
            .gap(px(2.))
            .bg(rgb(0x171719))
            .p(px(4.))
            .rounded(px(5.));
        if key != Panel::Surfaces {
            let label = if a.selection.len() > 1 {
                format!("{} selected", a.selection.len())
            } else if key == Panel::Objects {
                match a.s.figures.len() + a.editor().shapes().len() {
                    1 => "1 item".into(),
                    n => format!("{n} items"),
                }
            } else {
                "Objects".into()
            };
            body = body.child(
                row().justify_between().child(label).child(
                    row()
                        .gap(px(1.))
                        .child(
                            icon_button("trash", "Delete selected objects", false)
                                .opacity(if a.selection.is_empty() { 0.35 } else { 1. })
                                .on_click(cx.listener(|s, _, _, cx| {
                                    if !s.app.selection.is_empty() {
                                        s.edit(cx, App::remove_selected)
                                    }
                                })),
                        )
                        .child(self.add_menu(cx)),
                ),
            );
        } else {
            list = list.child(
                row()
                    .child(
                        choice(
                            ("floor", 0),
                            "Floor".into(),
                            a.selection.is_empty() && a.pane.is_none(),
                        )
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.switch_tab(Tab::Materials, cx);
                            s.app.choose(None, false);
                        })),
                    )
                    .child(controls::colour_dot(a.s.floor.color)),
            );
        }
        let items =
            a.s.figures
                .iter()
                .enumerate()
                .map(|(i, f)| (Item::Figure(i), f.is_visible))
                .chain(
                    a.editor()
                        .shapes()
                        .iter()
                        .enumerate()
                        .map(|(i, o)| (Item::Shape(i), o.is_visible)),
                );
        for (index, (item, visible)) in items.enumerate() {
            list = list.child(
                row()
                    .when(key == Panel::Objects, |r| {
                        r.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                                s.open_object_menu(item, input::position(e.position), cx);
                            }),
                        )
                    })
                    .child(
                        Switch::new(("object", index))
                            .xsmall()
                            .checked(visible)
                            .color(rgb(GOLD))
                            .on_change(cx.listener(move |s, v: &bool, _, cx| {
                                s.edit(cx, |a| match item {
                                    Item::Figure(i) => a.s.figures[i].is_visible = *v,
                                    Item::Shape(i) => {
                                        a.editor_mut().objects.items[i].is_visible = *v
                                    }
                                })
                            })),
                    )
                    .child(icon(
                        if matches!(item, Item::Figure(_)) {
                            "user"
                        } else {
                            "box"
                        },
                        14.,
                    ))
                    .child(
                        choice(
                            ("item", index),
                            item_name(a, item),
                            a.selection.contains(&item),
                        )
                        .on_click(cx.listener(
                            move |s, e: &gpui::ClickEvent, _, cx| {
                                s.switch_tab(
                                    match key {
                                        Panel::Surfaces => Tab::Materials,
                                        Panel::Objects => Tab::Builder,
                                        _ => Tab::Scene,
                                    },
                                    cx,
                                );
                                s.desk.build = Default::default();
                                s.app.choose(Some(item), e.modifiers().control);
                                cx.notify();
                            },
                        )),
                    )
                    .when(key == Panel::Surfaces, |r| {
                        let colour = match item {
                            Item::Figure(i) => a.s.figures[i].pose().material.color,
                            Item::Shape(i) => a.editor().shapes()[i].material.color,
                        };
                        r.child(controls::colour_dot(colour))
                    }),
            );
        }
        if key == Panel::Surfaces {
            list = self.pane_list(list, cx);
        }
        body.child(list)
    }
    pub fn open_object_menu(&mut self, item: Item, at: emath::Pos2, cx: &mut Context<Self>) {
        self.app.choose(Some(item), false);
        self.desk.build = room_tools::Building {
            object_menu: Some(at),
            ..Default::default()
        };
        cx.notify();
    }
    pub fn object_menu(
        &self,
        p: emath::Pos2,
        view: emath::Rect,
        item: Item,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = item_name(&self.app, item);
        let body = match item {
            Item::Shape(i) => self.shape_controls(&self.app.editor().shapes()[i], name, cx),
            Item::Figure(i) => stack()
                .child(self.size_header(name, cx))
                .child(self.counter(
                    "Height",
                    Scale,
                    self.app.s.figures[i].scale,
                    [0.1, 3.],
                    0.05 / scene::STANDING_METRES,
                    cx,
                )),
        };
        const WIDTH: f32 = 196.;
        let (left, right) = self
            .desk
            .panel_bounds(Panel::Objects)
            .filter(|r| r.contains(p))
            .map_or((p.x, p.x), |r| (r.left() - 4., r.right() + 4.));
        let x = if right + WIDTH + 8. > view.width() {
            left - WIDTH - 4.
        } else {
            right + 4.
        };
        panel()
            .bg(rgb(0x212124))
            .w(px(WIDTH))
            .left(px(x.max(4.)))
            .top(px(p.y.min(view.height() - 222.).max(4.)))
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.desk.build.object_menu = None;
                cx.notify();
            }))
            .child(body)
            .child(
                row()
                    .id("object-actions")
                    .border_t_1()
                    .border_color(rgba(0xffffff20))
                    .pt(px(5.))
                    .child(
                        action("Undo")
                            .flex_1()
                            .disabled(!self.app.history.can_undo())
                            .on_click(cx.listener(|s, _, _, cx| s.step(false, cx))),
                    )
                    .child(
                        action("Delete")
                            .flex_1()
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.desk.build.object_menu = None;
                                s.edit(cx, App::remove_selected);
                            })),
                    ),
            )
    }
    fn size_header(&self, name: String, cx: &mut Context<Self>) -> Div {
        row()
            .justify_between()
            .child(
                div()
                    .text_color(rgb(GOLD))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                icon_button("rotate-ccw", "Reset size & angle", false).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.edit(cx, |a| match a.selection.last().copied() {
                            Some(Item::Shape(i)) => {
                                let shape = &mut a.editor_mut().objects.items[i];
                                let old = 2. * shape.half_height();
                                shape.size = shapes::Shape::new(shape.kind, 0).size;
                                shape.rotation = Vec3::ZERO;
                                shape.resize_from_base(old);
                            }
                            Some(Item::Figure(i)) => {
                                let f = &mut a.s.figures[i];
                                f.pose_mut().angles[0] = Vec3::ZERO;
                                f.resize(1., a.r.rig_for(&f.model));
                                f.constrain_ground(a.r.rig_for(&f.model));
                            }
                            None => {}
                        })
                    },
                )),
            )
    }
    fn counter(
        &self,
        name: &'static str,
        field: Field,
        value: f32,
        limits: [f32; 2],
        increment: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let number = self.number(field, value, limits, cx);
        let step = |label: &'static str, amount: f32| {
            Button::new(format!("{name}{label}"))
                .label(label)
                .xsmall()
                .size(px(24.))
                .flex_shrink_0()
                .px_0()
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.edit(cx, |a| {
                        a.adjust(field, (value + amount).clamp(limits[0], limits[1]))
                    })
                }))
        };
        row()
            .gap(px(3.))
            .child(div().w(px(61.)).child(name))
            .child(step("−", -increment))
            .child(number)
            .child(step("+", increment))
    }
    fn shape_controls(&self, shape: &shapes::Shape, name: String, cx: &mut Context<Self>) -> Div {
        let mut body = stack().child(self.size_header(name, cx));
        let labels: &[_] = match shape.kind {
            Kind::Block => &["Width", "Height", "Depth"],
            Kind::Cylinder => &["Diameter", "Height"],
            Kind::Sphere => &["Diameter"],
            Kind::Plane => &["Width", "Height"],
        };
        for (i, &name) in labels.iter().enumerate() {
            body = body.child(self.counter(name, Size(i), shape.size[i], [0.02, 5.], 0.1 / M, cx));
        }
        if shape.kind != Kind::Sphere {
            body = body.child(heading("Rotation")).child(self.axes(
                Rotation,
                shape.rotation,
                [-180., 180.],
                cx,
            ));
        }
        body
    }
    pub fn environment(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut body = stack();
        let Some(item) = self.app.selection.last().copied() else {
            return body.child("Select an object to edit it.");
        };
        let p = match item {
            Item::Shape(i) => {
                let colour = self.app.editor().shapes()[i].material.color;
                let picker =
                    self.colour_select(controls::ColourTarget::Shape, colour, "Base colour", w, cx);
                let shape = &self.app.editor().shapes()[i];
                body = body
                    .child(self.shape_controls(shape, "Size".into(), cx))
                    .child(
                        row()
                            .child("Base colour")
                            .child(div().flex_1().child(picker)),
                    );
                if shape.kind == Kind::Plane {
                    body =
                        body.child(heading("Plane image"))
                            .child(action("Import image…").on_click(
                                cx.listener(|s, _, _, cx| s.import(files::Import::Plane, cx)),
                            ));
                    if let Some(img) = &shape.image {
                        body = body.child(
                            row()
                                .child(div().flex_1().truncate().child(img.name.clone()))
                                .child(icon_button("trash", "Remove image", false).on_click(
                                    cx.listener(|s, _, _, cx| {
                                        s.edit(cx, |a| {
                                            if let Some(plane) = a.editor_mut().selected_plane() {
                                                plane.image = None;
                                            }
                                        })
                                    }),
                                )),
                        );
                    }
                }
                shape.center
            }
            Item::Figure(i) => {
                let f = &self.app.s.figures[i];
                body =
                    body.child(row().child("Model").child(
                        div().flex_1().child(
                            dropdown(
                                controls::selector("Model", f.model.clone()),
                                self.app.r.models.iter().map(|(name, _)| {
                                    (name.clone(), *name == f.model, name.clone())
                                }),
                                cx,
                                move |s, model, _, cx| {
                                    s.edit(cx, |a| {
                                        let f = &mut a.s.figures[i];
                                        f.select(&model);
                                        f.constrain_ground(a.r.rig_for(&model));
                                    })
                                },
                            ),
                        ),
                    ));
                body = body.child(self.fields(&[("Height", Scale, f.scale, [0.1, 3.])], cx));
                if self
                    .app
                    .r
                    .models
                    .iter()
                    .any(|(name, id)| *name == f.model && self.app.r.rigs.contains_key(id))
                {
                    body = body.child(controls::segments(
                        "figure-mode",
                        [
                            ("Move", !self.desk.is_posing),
                            ("Pose", self.desk.is_posing),
                        ],
                        cx,
                        |s, i, cx| {
                            s.desk.is_posing = i == 1;
                            cx.notify();
                        },
                    ));
                    body = body.child(self.pose_list(cx));
                    if self.desk.is_posing {
                        return body.child(self.joint_controls(*f.pose(), w, cx));
                    }
                }
                f.position
            }
        };
        let is_ignored = match item {
            Item::Shape(i) => self.app.editor().shapes()[i].is_ground_ignored,
            Item::Figure(i) => self.app.s.figures[i].is_ground_ignored,
        };
        let mut actions = row().child(action("Floor").flex_1().on_click(cx.listener(
            move |s, _, _, cx| {
                s.edit(cx, |a| match item {
                    Item::Shape(i) => {
                        let shape = &mut a.editor_mut().objects.items[i];
                        shape.center.y = shape.floor_height();
                    }
                    Item::Figure(i) => {
                        let f = &mut a.s.figures[i];
                        let bottom =
                            a.r.rig_for(&f.model)
                                .map_or(0., |r| r.posed_records(f.pose())[0][1]);
                        f.position.y = -bottom * f.scale;
                    }
                })
            },
        )));
        if let Item::Figure(i) = item {
            actions = actions.child(action("Reset position").flex_1().on_click(cx.listener(
                move |s, _, _, cx| s.edit(cx, |a| a.s.figures[i].position = Vec3::ZERO),
            )));
        }
        body.child(heading("Position"))
            .child(self.axes(Position, p, [-100., 100.], cx))
            .child(check(
                "Ignore ground collision",
                is_ignored,
                cx,
                move |a, v| match item {
                    Item::Shape(i) => {
                        let shape = &mut a.editor_mut().objects.items[i];
                        shape.is_ground_ignored = v;
                        shape.constrain();
                    }
                    Item::Figure(i) => {
                        let f = &mut a.s.figures[i];
                        f.is_ground_ignored = v;
                        f.constrain_ground(a.r.rig_for(&f.model));
                    }
                },
            ))
            .child(actions)
    }
    pub fn builder(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let r = &self.app.s.room;
        let mut body = stack()
            .child(
                primary("←  Return to scene")
                    .on_click(cx.listener(|s, _, _, cx| s.switch_tab(Tab::Scene, cx))),
            )
            .child(controls::segments(
                "room-mode",
                [("Indoor", !r.is_outside), ("Outdoor", r.is_outside)],
                cx,
                |s, i, cx| {
                    if s.app.s.room.is_outside != (i == 1) {
                        s.edit(cx, |a| a.s.room.is_outside = i == 1);
                    }
                },
            ))
            .child(
                Switch::new("ground-plane")
                    .xsmall()
                    .label("Ground plane")
                    .checked(r.outline.is_empty())
                    .color(rgb(GOLD))
                    .tooltip("Hide the floor boundary. Switch off to restore the outline.")
                    .on_change(cx.listener(|s, _, _, cx| {
                        s.desk.build.draft = None;
                        s.desk.build.corner = None;
                        s.edit(cx, |a| a.s.room.toggle_floor(a.s.floor_size));
                    })),
            );
        if !r.is_outside {
            body = body
                .child(self.fields(
                    &[("Wall height", WallHeight, r.wall_height, [0.5, 20.])],
                    cx,
                ))
                .child(check("Ceiling", r.has_ceiling, cx, |a, v| {
                    a.s.room.has_ceiling = v
                }));
        }
        body = body.child(action("Reset view").on_click(cx.listener(|s, _, _, cx| {
            s.app.s.camera = builder_camera(&s.app.s);
            s.submit(false);
            cx.notify();
        })));
        self.building_controls(body, w, cx)
    }
    pub fn snap(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.app.s.room;
        let angle = |v: f32| {
            if v == 0. {
                "Free".to_owned()
            } else {
                format!("{v:.0}°")
            }
        };
        const SPACING: [f32; 6] = [0.05, 0.1, 0.25, 0.5, 1., 2.];
        const ANGLES: [f32; 7] = [0., 1., 5., 15., 30., 45., 90.];
        let grid = controls::segments(
            "spacing",
            SPACING.map(|v| (v.to_string(), (r.grid * M - v).abs() < 0.0001)),
            cx,
            |s, i, cx| s.edit(cx, |a| a.s.room.grid = SPACING[i] / M),
        );
        let rotation = controls::segments(
            "angle",
            ANGLES.map(|v| (angle(v), v == r.angle)),
            cx,
            |s, i, cx| s.edit(cx, |a| a.s.room.angle = ANGLES[i]),
        );
        let trigger = controls::selector(
            "Snap increments",
            format!("{:.2} m · {}", r.grid * M, angle(r.angle)),
        );
        let picks = gpui::component::popover::Popover::new("snap-picks")
            .anchor(gpui::Anchor::TopRight)
            .trigger(trigger)
            .child(
                stack()
                    .w(px(296.))
                    .text_size(px(13.))
                    .child(heading("Quick picks"))
                    .child(self.fields(&[("Grid size", Grid, r.grid, [0.05, 2. / M])], cx))
                    .child(grid)
                    .child(div().mt(px(3.)).child("Rotation"))
                    .child(rotation),
            );
        row()
            .child(
                Switch::new("Snap")
                    .label("Snap")
                    .color(rgb(GOLD))
                    .xsmall()
                    .checked(r.is_snapping)
                    .tooltip("Snap movement and rotation. Free keeps grid snapping on.")
                    .on_change(
                        cx.listener(|s, v: &bool, _, cx| s.edit(cx, |a| a.s.room.is_snapping = *v)),
                    ),
            )
            .child(div().flex_1().min_w_0().child(picks))
    }
}

pub fn grid(s: &Scene, rect: emath::Rect) -> impl IntoElement {
    let camera = s.camera;
    let spacing = s.room.grid;
    let c = room::centroid(&s.room.outline);
    let n = ((camera.height * rect.aspect_ratio().max(1.) / spacing).ceil() as i32).clamp(1, 160);
    let middle = (c / spacing).round() * spacing;
    gpui::canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            let mut path = gpui::PathBuilder::stroke(px(0.8));
            for i in -n..=n {
                for transpose in [false, true] {
                    let point = |j: i32| {
                        let (x, z) = if transpose { (j, i) } else { (i, j) };
                        let p = middle + glam::vec2(x as f32, z as f32) * spacing;
                        let (pos, _) = camera.project(rect, Vec3::new(p.x, 0., p.y))?;
                        Some(gpui::point(px(pos.x), px(pos.y)))
                    };
                    if let (Some(a), Some(b)) = (point(-n), point(n)) {
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
            }
            if let Ok(path) = path.build() {
                w.paint_path(path, rgba(0x80808957));
            }
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn place_and_resize_keeps_the_base_on_the_grid_and_respects_round_shapes() {
        let mut a = App::new().unwrap();
        a.tab = Tab::Builder;
        let at = glam::vec2(-0.5, 1.);
        for kind in [Kind::Block, Kind::Plane, Kind::Sphere, Kind::Cylinder] {
            a.begin_edit();
            a.add_object("", Some(kind), Some(at));
            a.finish_edit();
            let initial = a.editor().shapes().last().unwrap().clone();
            let base = initial.center.y - initial.half_height();
            a.begin_edit();
            a.adjust(Size(0), 1.5);
            if kind != Kind::Sphere {
                a.adjust(Size(1), 1.1);
                a.adjust(Rotation(0), 27.);
            }
            a.finish_edit();
            let shape = a.editor().shapes().last().unwrap();
            assert_eq!([shape.center.x, shape.center.z], at.to_array());
            assert!((shape.center.y - shape.half_height() - base).abs() < 1e-5);
            assert_eq!(
                shape.size.z,
                if matches!(kind, Kind::Block | Kind::Plane) {
                    initial.size.z
                } else {
                    1.5
                }
            );
            a.undo();
            assert!(a.editor().shapes().last().unwrap() == &initial);
        }
    }
}
