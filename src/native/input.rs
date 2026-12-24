use super::*;
use emath::{Pos2, Rect, Vec2, pos2};
use glam::Vec3;
use gpui::{
    Focusable, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    ScrollEvent,
};
use std::time::{Duration, Instant};

pub fn rect(w: &Window) -> Rect {
    let size = w.viewport_size();
    Rect::from_min_max(Pos2::ZERO, pos2(size.width.into(), size.height.into()))
}
pub fn position(p: Point<Pixels>) -> Pos2 {
    pos2(p.x.into(), p.y.into())
}
pub enum Drag {
    Orbit {
        last: Pos2,
        pivot: Option<Vec3>,
        click: Option<Option<Item>>,
        is_dragged: bool,
        is_orbit_enabled: bool,
    },
    Look {
        last: Pos2,
        pointer: Option<Box<platform::PointerLock>>,
        is_descending: bool,
    },
    Pivot(Pos2, f32),
    Move(ui::movement::Movement),
    Scale(ui::gizmo::Sizing),
    Toolbar(Vec2),
    Joint(usize, usize, camera::Ring, Pos2),
    Rotate(ui::rotation::Rotation),
    Slider,
    Build(Pos2, ui::room_tools::Handle),
    Opening(ui::wall::OpeningDrag),
    Panel(ui::PanelDrag),
    Scrub(ui::Scrub),
}
impl App {
    pub fn handle_pivot(&self) -> Option<Vec3> {
        if self.nav.is_clean {
            return None;
        }
        let world = match self.tab {
            Tab::Scene | Tab::Builder => match *self.selection.last()? {
                Item::Figure(i) if self.s.figures[i].is_visible => {
                    self.figure_pivot(&self.s.figures[i])
                }
                Item::Shape(i) if self.editor().shapes()[i].is_visible => {
                    self.editor().shapes()[i].center
                }
                _ => return None,
            },
            Tab::Lights => {
                let Inspect::Lamp(i) = self.lights.selected else {
                    return None;
                };
                let l = &self.s.lighting.lamps[i];
                if self.lights.is_aiming && !l.is_manual {
                    l.target
                } else {
                    l.position
                }
            }
            _ => return None,
        };
        Some(world)
    }
    pub fn translate(&mut self, delta: Vec3) {
        if self.tab == Tab::Lights
            && let Inspect::Lamp(i) = self.lights.selected
        {
            let lamp = &mut self.s.lighting.lamps[i];
            if self.lights.is_aiming && !lamp.is_manual {
                lamp.follow = None;
                lamp.target += delta;
            } else {
                lamp.move_to(lamp.position + delta);
            }
            return;
        }
        self.move_selection(delta);
    }
    pub fn move_selection(&mut self, delta: Vec3) {
        for item in self.selection.iter().copied() {
            match item {
                Item::Shape(i) => {
                    let s = &mut self.editors[self.s.is_study as usize].objects.items[i];
                    s.center += delta;
                    s.constrain();
                }
                Item::Figure(i) => {
                    let f = &mut self.s.figures[i];
                    f.position += delta;
                    f.constrain_ground(self.r.rig_for(&f.model));
                }
            }
        }
    }
}
impl Studio {
    fn cancel_transform(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.app.cancel_edit();
        self.submit(false);
        cx.notify();
    }
    pub fn press(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.button == MouseButton::Right
            && matches!(self.drag, Some(Drag::Move(_) | Drag::Rotate(_)))
        {
            self.cancel_transform(cx);
            return;
        }
        if self.is_prompting || self.drag.is_some() {
            return;
        }
        self.focus.focus(w, cx);
        let p = position(e.position);
        let view = self.app.s.camera.frame(rect(w));
        if !view.contains(p) {
            return;
        }
        if e.button == MouseButton::Left
            && (e.modifiers.shift || e.modifiers.control)
            && !e.modifiers.alt
            && self.desk.build.detail.is_none()
            && self.pose_handles(view).is_none()
            && let Some(gizmo) = self.app.gizmo(view, self.desk.gizmo.mode)
            && let Some(drag @ (Drag::Move(_) | Drag::Rotate(_))) =
                gizmo.press(p, e.modifiers.shift)
        {
            self.drag = Some(drag);
            cx.notify();
            return;
        }
        if e.button == MouseButton::Left
            && e.modifiers.shift
            && !self.app.s.camera.is_ortho
            && self.app.s.camera.lens.is_some()
            && self.app.tab != Tab::Builder
        {
            if let Some(distance) = self.app.focus_at(view, p) {
                self.edit(cx, |a| a.adjust(ui::Field::Focus, distance));
            }
            return;
        }
        if self.desk.build.detail.is_some() {
            if e.button == MouseButton::Left {
                self.press_opening(view, p, cx);
            }
            return;
        }
        if self.app.tab == Tab::Builder
            && e.button != MouseButton::Middle
            && !e.modifiers.alt
            && self.build_press(e, view, cx)
        {
            return;
        }
        let is_posing = if e.button == MouseButton::Left
            && !e.modifiers.alt
            && !e.modifiers.control
            && let Some(pose) = self.pose_handles(view)
        {
            if let Some(joint) = pose.joint_at(p) {
                self.desk.joint = joint;
                cx.notify();
                return;
            }
            if let Some((axis, ring)) = pose.ring_at(p) {
                self.drag = Some(Drag::Joint(self.desk.joint, axis, ring, p));
                return;
            }
            true
        } else {
            false
        };
        if e.button == MouseButton::Left
            && !e.modifiers.alt
            && !e.modifiers.control
            && !is_posing
            && let Some(gizmo) = self.app.gizmo(view, self.desk.gizmo.mode)
            && let Some(drag) = gizmo.press(p, false)
        {
            self.drag = Some(drag);
            cx.notify();
            return;
        }
        if !self.app.nav.is_clean
            && e.button == MouseButton::Left
            && !e.modifiers.alt
            && self.app.tab != Tab::Builder
        {
            let camera = self.app.s.camera;
            if !self.app.nav.is_locked
                && self.app.tab == Tab::Camera
                && let Some(point) = camera.orbit_point
                && let Some((center, scale)) = camera.project(view, point)
                && center.distance(p) <= 15.
            {
                self.drag = Some(Drag::Pivot(p, scale));
                return;
            }
            let lamp = self
                .app
                .lamp_handles(view)
                .filter(|(_, center, _)| center.distance(p) <= 16.)
                .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)));
            if let Some((i, _, _)) = lamp {
                self.switch_tab(Tab::Lights, cx);
                self.app.pane = None;
                self.app
                    .lights
                    .choose(Inspect::Lamp(i), e.modifiers.control);
                if !e.modifiers.control {
                    self.app.lights.is_aiming = false;
                }
                return;
            }
        }
        let a = &mut self.app;
        let camera = a.s.camera;
        match e.button {
            MouseButton::Left | MouseButton::Middle => {
                let is_orbit = e.modifiers.alt || e.button == MouseButton::Middle;
                if matches!(a.tab, Tab::Materials | Tab::Lights)
                    && !is_orbit
                    && a.s.room.panes().next().is_some()
                    && let Some(id) =
                        a.s.room
                            .pick_pane(&a.s.room.geometry(a.editor().shapes()), camera.ray(view, p))
                {
                    a.choose(None, false);
                    a.pane = Some(id);
                    self.switch_tab(Tab::Materials, cx);
                    cx.notify();
                    return;
                }
                let is_drawing = a.tab == Tab::Builder
                    && matches!(
                        self.desk.build.tool,
                        ui::room_tools::Tool::Floor | ui::room_tools::Tool::Wall
                    );
                let hit = if is_drawing || is_orbit {
                    None
                } else {
                    a.pick_object(view, p)
                };
                if let Some(item) = hit
                    && (a.tab == Tab::Builder || a.nav.is_locked || e.modifiers.control)
                {
                    if a.tab == Tab::Builder {
                        self.desk.build = Default::default();
                    }
                    if e.modifiers.control
                        || !a.selection.contains(&item)
                        || !matches!(a.tab, Tab::Scene | Tab::Builder | Tab::Materials)
                    {
                        a.choose(hit, e.modifiers.control);
                    }
                } else if !a.nav.is_locked || a.tab == Tab::Builder {
                    self.drag = Some(Drag::Orbit {
                        last: p,
                        pivot: (a.tab == Tab::Builder).then(|| {
                            let c = room::centroid(&a.s.room.outline);
                            Vec3::new(c.x, 0., c.y)
                        }),
                        click: (!is_orbit).then_some(hit),
                        is_dragged: false,
                        is_orbit_enabled: is_orbit
                            || a.tab != Tab::Builder
                            || (self.desk.build.is_idle()
                                && a.selection.is_empty()
                                && hit.is_none()),
                    });
                } else if !is_orbit {
                    a.choose(None, false);
                }
            }
            MouseButton::Right if !a.nav.is_locked && a.tab != Tab::Builder => {
                self.drag = Some(Drag::Look {
                    last: p,
                    pointer: self.layer.lock_pointer(w.scale_factor()).map(Box::new),
                    is_descending: e.modifiers.control,
                });
                self.start_flight(w, cx);
            }
            _ => {}
        }
        cx.notify();
    }
    pub fn motion(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.desk.build.detail.is_some() {
            self.wall_cursor(rect(w), position(e.position), cx);
        } else {
            self.building_cursor(e, w, cx);
        }
        if matches!(self.drag, Some(Drag::Build(..))) {
            self.build_pointer(
                rect(w),
                position(e.position),
                e.pressed_button.is_none(),
                cx,
            );
            if e.pressed_button.is_none() {
                self.release(cx);
            }
            return;
        }
        let Some(drag) = self.drag.as_mut() else {
            let toolbar = &mut self.desk.gizmo;
            if toolbar.mode == ui::gizmo::Mode::Rotate {
                let active = self
                    .app
                    .gizmo(self.app.s.camera.frame(rect(w)), toolbar.mode)
                    .is_some_and(|g| g.trackball_at(position(e.position)));
                if active != toolbar.is_trackball_hovered {
                    toolbar.is_trackball_hovered = active;
                    cx.notify();
                }
            }
            let hovered = if matches!(toolbar.mode, ui::gizmo::Mode::Move | ui::gizmo::Mode::All)
                && self.desk.build.detail.is_none()
            {
                self.app
                    .gizmo(self.app.s.camera.frame(rect(w)), toolbar.mode)
                    .and_then(|g| g.movement_at(position(e.position)))
            } else {
                None
            };
            if hovered != toolbar.hovered {
                toolbar.hovered = hovered;
                cx.notify();
            }
            return;
        };
        if matches!(drag, Drag::Slider) {
            return;
        }
        if e.pressed_button.is_none() {
            self.release(cx);
            return;
        }
        let p = position(e.position);
        let a = &mut self.app;
        let view = a.s.camera.frame(rect(w));
        match drag {
            Drag::Build(..) => return,
            Drag::Rotate(r) => r.change(a, view, p, e.modifiers.shift, e.modifiers.control),
            Drag::Joint(joint, axis, ring, last) => {
                let delta = ring.delta(a.s.camera, view, *last, p).to_degrees();
                *last = p;
                if delta == 0. {
                    return;
                }
                a.begin_edit();
                a.edit_pose(|rig| {
                    rig.selected = *joint;
                    rig.axis = *axis;
                    rig.set_angle(rig.pose().angle(*joint)[*axis] + delta);
                });
            }
            Drag::Move(m) => m.change(a, view, p, e.modifiers.shift, e.modifiers.control),
            Drag::Orbit {
                last,
                pivot,
                is_dragged,
                is_orbit_enabled,
                ..
            } => {
                if !*is_dragged && p.distance(*last) < 2. {
                    return;
                }
                *is_dragged = true;
                if !*is_orbit_enabled {
                    return;
                }
                let mut delta = p - *last;
                if a.tab == Tab::Builder {
                    delta = -delta;
                    delta.y = ((a.s.camera.pitch + delta.y * 0.005).clamp(-1.5, -0.15)
                        - a.s.camera.pitch)
                        / 0.005;
                }
                let target = *pivot.get_or_insert_with(|| a.orbit_target(view));
                a.s.camera.orbit(target, delta);
                *last = p;
            }
            Drag::Pivot(last, scale) => {
                let camera = &mut a.s.camera;
                let delta = camera.drag(p - *last, *scale);
                if let Some(pivot) = &mut camera.orbit_point {
                    *pivot += delta;
                }
                *last = p;
            }
            Drag::Look { last, pointer, .. } => {
                if pointer.as_ref().is_some_and(|lock| lock.is_locked()) {
                    return;
                }
                a.s.camera.fly(p - *last, Vec3::ZERO, 0., 0.);
                *last = p;
            }
            Drag::Toolbar(offset) => {
                self.desk.gizmo.position = Some(p - *offset);
                cx.notify();
                return;
            }
            Drag::Scale(sizing) => {
                a.begin_edit();
                sizing.apply(a, p);
            }
            Drag::Panel(grab) => {
                self.desk.move_panel(grab, p);
                cx.notify();
                return;
            }
            Drag::Scrub(scrub) => {
                let delta = p.x - scrub.start;
                if delta.abs() < 2. && !scrub.is_dragged {
                    return;
                }
                scrub.is_dragged = true;
                a.begin_edit();
                let mut value = if scrub.field == ui::Field::Shutter {
                    scrub.value * (delta / 40.).exp2()
                } else {
                    scrub.value + delta * scrub.step
                };
                let room = &a.s.room;
                if matches!(scrub.field, ui::Field::Rotation(_)) && a.tab == Tab::Builder {
                    value = scrub.value + room.snap_angle(value - scrub.value);
                }
                a.adjust(scrub.field, value.clamp(scrub.min, scrub.max));
            }
            Drag::Slider | Drag::Opening(_) => return,
        }
        let moving = !matches!(drag,Drag::Scrub(scrub) if scrub.field.is_display_only(a));
        self.submit(moving);
        cx.notify();
    }
    pub fn release(&mut self, cx: &mut Context<Self>) {
        let mut drag = self.drag.take();
        if matches!(drag, Some(Drag::Panel(_))) {
            self.desk.save_layout();
        }
        if let Some(Drag::Opening(d)) = drag {
            self.finish_opening(d, cx);
            return;
        }
        if let Some(Drag::Look {
            pointer: Some(ref mut lock),
            ..
        }) = drag
        {
            let delta = lock.delta();
            if delta != Vec2::ZERO {
                self.app.s.camera.fly(delta, Vec3::ZERO, 0., 0.);
                self.submit(!self.keys.is_empty());
            }
        }
        if let Some(Drag::Orbit {
            is_dragged: false,
            click: Some(click),
            ..
        }) = drag
        {
            if !click.is_some_and(|item| self.app.selection.contains(&item))
                || !matches!(self.app.tab, Tab::Scene | Tab::Materials | Tab::Builder)
            {
                self.app.choose(click, false);
            }
            if self.app.tab == Tab::Builder {
                self.desk.build = ui::room_tools::Building::idle();
            }
        }
        if matches!(
            drag,
            Some(
                Drag::Build(..)
                    | Drag::Rotate(_)
                    | Drag::Joint(..)
                    | Drag::Move(..)
                    | Drag::Scale(..)
                    | Drag::Slider
                    | Drag::Scrub(_)
            )
        ) {
            self.app.follow_targets();
            self.app.finish_edit();
        }
        if self.is_moving && self.keys.is_empty() {
            self.submit(false);
        }
        cx.notify();
    }
    pub fn zoom(&mut self, e: &ScrollEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !self
            .app
            .s
            .camera
            .frame(rect(w))
            .contains(position(e.position))
            || self.desk.build.detail.is_some()
            || (self.app.nav.is_locked && self.app.tab != Tab::Builder)
            || self.drag.is_some()
        {
            return;
        }
        self.app
            .s
            .camera
            .zoom(e.delta.pixel_delta(px(32.)).y.into());
        self.submit(true);
        self.wheel_revision += 1;
        let revision = self.wheel_revision;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(130))
                .await;
            let _ = this.update(cx, |s, cx| {
                if revision == s.wheel_revision
                    && s.drag.is_none()
                    && s.keys.is_empty()
                    && s.is_moving
                {
                    s.release(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub fn step(&mut self, is_redo: bool, cx: &mut Context<Self>) {
        self.release(cx);
        if let Some(scene_camera) = &mut self.desk.camera {
            std::mem::swap(scene_camera, &mut self.app.s.camera);
            self.app.step_edit(is_redo);
            std::mem::swap(scene_camera, &mut self.app.s.camera);
        } else {
            self.app.step_edit(is_redo);
        }
        if !self.app.selection.is_empty() {
            self.app.pane = None;
        }
        let detail = self
            .desk
            .build
            .detail
            .take()
            .filter(|d| !self.app.s.room.is_outside && d.index < self.app.s.room.walls.len())
            .map(|d| ui::wall::Detail::new(d.index, d.is_door));
        self.desk.build = ui::room_tools::Building {
            wall: detail.as_ref().map(|d| d.index),
            detail,
            tool: self.desk.build.tool,
            ..Default::default()
        };
        self.submit(false);
        cx.notify();
    }
    pub fn modifiers(
        &mut self,
        e: &gpui::ModifiersChangedEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Drag::Rotate(r)) = &mut self.drag {
            let view = self.app.s.camera.frame(rect(w));
            r.change(
                &mut self.app,
                view,
                r.last,
                e.modifiers.shift,
                e.modifiers.control,
            );
            self.submit(true);
            cx.notify();
        }
        if let Some(Drag::Move(m)) = &mut self.drag {
            let view = self.app.s.camera.frame(rect(w));
            m.modifiers(&mut self.app, view, e.modifiers);
            self.submit(true);
            cx.notify();
        }
        if let Some(Drag::Look { is_descending, .. }) = &mut self.drag {
            *is_descending = e.modifiers.control;
        }
    }
    fn start_flight(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.last_move.is_none() {
            self.last_move = Some(Instant::now() - Duration::from_millis(16));
            self.fly(w, cx);
        }
    }
    fn fly(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let last = self.last_move.take().unwrap();
        if self.app.nav.is_locked || self.app.tab == Tab::Builder || self.is_prompting {
            self.keys.clear();
            if self.drag.is_none() || matches!(self.drag, Some(Drag::Look { .. })) {
                self.release(cx);
            }
            return;
        }
        let (look, is_descending) = match &mut self.drag {
            Some(Drag::Look {
                pointer,
                is_descending,
                ..
            }) => (
                pointer.as_mut().map_or(Vec2::ZERO, |lock| lock.delta()),
                *is_descending,
            ),
            _ if self.keys.is_empty() => return,
            _ => (Vec2::ZERO, false),
        };
        let key = |k: &str| self.keys.contains(k) as u8 as f32;
        let keys = glam::vec3(
            key("d") - key("a"),
            key("space") - is_descending as u8 as f32,
            key("w") - key("s"),
        );
        let now = Instant::now();
        if look != Vec2::ZERO || keys != Vec3::ZERO {
            self.app
                .s
                .camera
                .fly(look, keys, (now - last).as_secs_f32(), self.app.nav.speed);
            self.submit(true);
            cx.notify();
        }
        self.last_move = Some(now);
        cx.on_next_frame(w, Self::fly);
    }
    pub fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_prompting {
            return;
        }
        let key = e.keystroke.key.as_str();
        if key == "escape" && matches!(self.drag, Some(Drag::Build(..))) {
            self.desk.build.start = None;
            self.cancel_transform(cx);
            return;
        }
        if key == "escape" && self.desk.build.start.take().is_some() {
            cx.notify();
            return;
        }
        if matches!(self.drag, Some(Drag::Rotate(_))) {
            match key {
                "escape" => self.cancel_transform(cx),
                "enter" => self.release(cx),
                _ => {}
            }
            return;
        }
        if let Some(Drag::Move(m)) = &mut self.drag {
            if key == "escape" {
                self.cancel_transform(cx);
            } else if key == "enter" {
                self.release(cx);
            } else if !e.is_held && m.lock(key, e.keystroke.modifiers.shift) {
                let view = self.app.s.camera.frame(rect(w));
                m.modifiers(&mut self.app, view, e.keystroke.modifiers);
                self.submit(true);
                cx.notify();
            }
            return;
        }
        let is_naming_view = self
            .desk
            .view_name
            .as_ref()
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(w));
        let is_naming_pose = self
            .desk
            .pose_draft
            .as_ref()
            .is_some_and(|draft| draft.name.read(cx).focus_handle(cx).is_focused(w));
        if self.desk.text.is_some() || is_naming_view || is_naming_pose {
            if key == "escape" {
                self.desk.text = None;
                if is_naming_pose {
                    self.desk.pose_draft = None;
                }
                self.focus.focus(w, cx);
                cx.notify();
            }
            return;
        }
        if key == "escape" && self.app.tab == Tab::Scene && self.desk.pose_draft.take().is_some() {
            self.focus.focus(w, cx);
            cx.notify();
            return;
        }
        let m = e.keystroke.modifiers;
        if m.control && !matches!(self.drag, Some(Drag::Look { .. })) {
            match key {
                "s" => self.save(m.shift, w, cx),
                "o" => self.open(w, cx),
                "n" => self.request(files::Action::New, w, cx),
                "q" => self.request(files::Action::Close, w, cx),
                "z" | "y" => self.step(m.shift || key == "y", cx),
                _ => return,
            }
        } else {
            match key {
                "escape" if self.desk.build.object_menu.take().is_some() => cx.notify(),
                "escape" if self.desk.build.detail.is_some() => {
                    self.drag = None;
                    self.desk.build.detail = None;
                    cx.notify();
                }
                "escape" => {
                    self.release(cx);
                    self.desk.build = ui::room_tools::Building::idle();
                    self.app.choose(None, false);
                    self.notice = Some(Notice::Dismiss);
                    self.app.nav.is_clean = false;
                    cx.notify();
                }
                "delete" if self.drag.is_none() => self.delete(cx),
                "a" | "s" | "d" | "w" | "space"
                    if !self.app.nav.is_locked && self.app.tab != Tab::Builder =>
                {
                    self.keys.insert(key.into());
                    self.start_flight(w, cx);
                }
                _ => return,
            }
        }
        cx.stop_propagation();
    }
}
