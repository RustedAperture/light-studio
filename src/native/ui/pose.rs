use super::*;
use controls::{check, selector, stack};
use gpui::component::input::{Input, InputEvent, InputState};

pub struct Draft {
    index: Option<usize>,
    pub name: Entity<InputState>,
}

impl Studio {
    pub(super) fn sync_pose_target(&mut self) {
        let target = match self.app.selection.last() {
            Some(&Item::Figure(i)) => self.app.s.figures.get(i).map(|f| (i, f.model.as_str())),
            _ => None,
        };
        if target
            != self
                .desk
                .pose_target
                .as_ref()
                .map(|(i, model)| (*i, model.as_str()))
        {
            if self.desk.pose_target.is_some() {
                self.desk.pose_draft = None;
                self.poses.selected = None;
            }
            self.desk.is_hand_posing = false;
            self.desk.joint = 3;
            self.desk.pose_target = target.map(|(i, model)| (i, model.to_owned()));
        }
    }

    fn begin_pose(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let value = index
            .map(|i| self.poses.entries[i].0.clone())
            .unwrap_or_default();
        let name = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("Pose name")
                .default_value(value)
        });
        cx.subscribe_in(&name, w, |s, input, event: &InputEvent, w, cx| {
            if !s
                .desk
                .pose_draft
                .as_ref()
                .is_some_and(|draft| draft.name == *input)
            {
                return;
            }
            match event {
                InputEvent::PressEnter { .. } => s.store_pose(w, cx),
                InputEvent::Focus => s.keys.clear(),
                InputEvent::Change => cx.notify(),
                _ => {}
            }
        })
        .detach();
        name.update(cx, |state, cx| {
            state.focus(w, cx);
            state.select_all(w, cx);
        });
        self.keys.clear();
        self.desk.pose_draft = Some(Draft { index, name });
        cx.notify();
    }

    fn finish_pose(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.desk.pose_draft = None;
        self.focus.focus(w, cx);
        cx.notify();
    }

    fn store_pose(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_pose_target();
        let (Some(draft), Some(&Item::Figure(i))) =
            (&self.desk.pose_draft, self.app.selection.last())
        else {
            return;
        };
        let name = draft.name.read(cx).value();
        if self
            .poses
            .save_pose(draft.index, &name, self.app.s.figures[i].pose())
        {
            self.finish_pose(w, cx);
        } else {
            cx.notify();
        }
    }

    pub(super) fn pose_list(&self, cx: &mut Context<Self>) -> Div {
        let selected = self.poses.selected;
        let current = selected.map_or("Choose pose", |i| &self.poses.entries[i].0);
        let mut body = stack();
        if let Some(draft) = &self.desk.pose_draft {
            let name = draft.name.read(cx).value();
            let is_valid = self.poses.is_name_available(draft.index, &name);
            body = body.child(
                row()
                    .child("Pose")
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&draft.name).xsmall()),
                    )
                    .child(
                        action(if draft.index.is_some() {
                            "Update"
                        } else {
                            "Save"
                        })
                        .disabled(!is_valid)
                        .tooltip("Save the current pose across projects")
                        .on_click(cx.listener(|s, _, w, cx| s.store_pose(w, cx))),
                    )
                    .child(
                        action("Cancel").on_click(cx.listener(|s, _, w, cx| s.finish_pose(w, cx))),
                    ),
            );
            if !is_valid && !name.trim().is_empty() {
                body = body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(accent()))
                        .child("Pose name already in use"),
                );
            }
        } else {
            let is_writable = self.poses.path.is_some();
            let is_editable = is_writable && selected.is_some();
            body = body.child(
                row()
                    .gap(px(3.))
                    .child("Pose")
                    .child(
                        div().min_w_0().flex_1().child(dropdown(
                            selector("Pose", current.to_owned())
                                .tooltip(current.to_owned())
                                .disabled(self.poses.entries.is_empty()),
                            self.poses
                                .entries
                                .iter()
                                .enumerate()
                                .map(|(i, (name, _))| (name.clone(), Some(i) == selected, i)),
                            cx,
                            |s, i, _, cx| {
                                let data = s.poses.entries[i].1.clone();
                                s.poses.selected = Some(i);
                                s.edit(cx, |a| a.edit_pose(|r| data.apply(r)));
                            },
                        )),
                    )
                    .child(
                        icon_button("plus", "Add pose", false)
                            .disabled(!is_writable)
                            .on_click(cx.listener(|s, _, w, cx| s.begin_pose(None, w, cx))),
                    )
                    .child(
                        icon_button("pencil", "Edit pose", false)
                            .disabled(!is_editable)
                            .on_click(
                                cx.listener(|s, _, w, cx| s.begin_pose(s.poses.selected, w, cx)),
                            ),
                    )
                    .child(
                        icon_button("trash", "Delete pose from all projects", false)
                            .disabled(!is_editable)
                            .on_click(cx.listener(|s, _, _, cx| {
                                if let Some(i) = s.poses.selected {
                                    let mut next = s.poses.entries.clone();
                                    next.remove(i);
                                    s.poses.save(next, None);
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        if !self.poses.error.is_empty() {
            body = body.child(
                div()
                    .text_color(rgb(accent()))
                    .child(self.poses.error.clone()),
            );
        }
        body
    }

    pub(super) fn joint_controls(
        &mut self,
        pose: rig::Pose,
        names: Vec<(usize, String)>,
        is_imported: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some((j, label)) = names
            .iter()
            .find(|(i, _)| *i == self.desk.joint)
            .or(names.first())
            .cloned()
        else {
            return stack();
        };
        self.desk.joint = j;
        let mut body = stack().child(row().child("Joint").child(div().flex_1().child(dropdown(
            selector("Joint", label),
            names.into_iter().map(|(i, name)| (name, i == j, i)),
            cx,
            |s, i, _, cx| {
                s.desk.joint = i;
                cx.notify();
            },
        ))));
        for axis in handles::XYZ {
            let (label, color) = handles::AXES[axis];
            let [lo, hi] = handles::axis_limits(axis, pose.editable_range(j, axis));
            let line = if lo < hi {
                self.control(
                    Field::Joint(j, axis),
                    label,
                    handles::axis_value(axis, pose.angle(j)[axis]),
                    [lo, hi],
                    w,
                    cx,
                )
            } else {
                row()
                    .h(px(23.))
                    .text_size(px(12.))
                    .child(label)
                    .child(div().ml_auto().text_color(rgb(MUTED)).child("Locked"))
                    .child(
                        div()
                            .w(px(66.))
                            .text_center()
                            .text_color(rgb(MUTED))
                            .child("0.0°"),
                    )
            };
            body = body.child(line.text_color(rgb(color)));
        }
        body.when(!is_imported, |body| {
            body.child(check("Joint limits", pose.limits, cx, |a, v| {
                a.edit_pose(|r| r.limits = v)
            }))
        })
        .child(
            row()
                .child(
                    action("Reset joint")
                        .flex_1()
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.edit(cx, |a| a.edit_pose(|r| r.reset_joint(j)))
                        })),
                )
                .child(action("Reset pose").flex_1().on_click(
                    cx.listener(|s, _, _, cx| s.edit(cx, |a| a.edit_pose(rig::Rig::reset_pose))),
                )),
        )
        .child(
            div()
                .text_color(rgb(MUTED))
                .text_size(px(12.))
                .child("Select a dot, then drag a ring."),
        )
    }
}
