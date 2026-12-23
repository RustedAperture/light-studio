use super::*;
use controls::{selector, stack};
use gpui::component::progress::Progress as ProgressBar;
use renderer::Reuse;
use resolution::Resolution;
use worker::Export;

const TIPS: &str = include_str!("../../../docs/rendering-tooltips.txt");

fn with_help(label: &'static str, control: Div) -> Div {
    let section = if label == "Export" {
        "Project"
    } else {
        "Rendering"
    };
    row()
        .child(control.flex_1().min_w_0())
        .child(controls::setting_tip(TIPS, section, label))
}

fn resolution_row(
    label: &'static str,
    automatic: &'static str,
    current: Resolution,
    [width, height]: [u32; 2],
    is_enabled: bool,
    cx: &Context<Studio>,
    change: impl Fn(&mut Studio, Resolution, &mut Context<Studio>) + 'static,
) -> Div {
    use Resolution::*;
    let choices = [
        (Automatic, automatic),
        (Hd, "720p"),
        (FullHd, "1080p"),
        (Qhd, "1440p"),
        (Uhd, "4K"),
    ];
    row().child(div().w(px(61.)).child(label)).child(
        div().flex_1().child(dropdown(
            selector(
                label,
                format!("{}  ·  {width} × {height}", choices[current as usize].1),
            )
            .disabled(!is_enabled),
            choices.map(|(v, name)| (name.into(), v == current, v)),
            cx,
            move |s, v, _, cx| change(s, v, cx),
        )),
    )
}
fn render_switch(
    label: &'static str,
    is_checked: bool,
    is_enabled: bool,
    cx: &mut Context<Studio>,
    change: impl Fn(&mut App, bool) + 'static,
) -> Div {
    row()
        .h(px(22.))
        .justify_between()
        .child(
            Switch::new(label)
                .label(label)
                .checked(is_checked)
                .xsmall()
                .color(rgb(GOLD))
                .disabled(!is_enabled)
                .on_change(cx.listener(move |s, v: &bool, _, cx| s.edit(cx, |a| change(a, *v)))),
        )
        .child(controls::setting_tip(TIPS, "Rendering", label))
}

impl App {
    fn path_tracing(&mut self, on: bool) {
        if !on && self.s.depth > 0 {
            self.saved_bounces = self.s.depth;
            self.s.depth = 0;
        } else if on && self.s.depth == 0 {
            self.s.depth = self.saved_bounces;
        }
    }
}
impl Studio {
    fn settled_samples(&self) -> u32 {
        self.progress
            .as_ref()
            .filter(|p| !self.is_moving && p.revision == self.revision)
            .map_or(0, |p| p.samples)
    }

    fn start_export(&mut self, cx: &mut Context<Self>) {
        if self.export_samples.is_some() || self.settled_samples() != self.app.s.samples {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        self.export_samples = Some(0);
        self.notice = Some(Notice::Dismiss);
        let mut frame = self.app.frame(self.size, false, self.revision);
        frame.scene.is_builder_view = false;
        frame.export = Some((self.export_size, tx));
        self.worker.submit(frame, None);
        cx.spawn(async move |this, cx| {
            let notice = loop {
                match rx.recv().await {
                    Ok(Export::Samples(count)) => {
                        if this
                            .update(cx, |s, cx| {
                                s.export_samples = Some(count);
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    Ok(Export::Done(Ok(path))) => {
                        break Notice::Info(format!("Saved {}", path.display()));
                    }
                    Ok(Export::Done(Err(e))) => {
                        break Notice::Error(format!("Export failed · {e}"));
                    }
                    Err(_) => break Notice::Info("Export cancelled".into()),
                }
            };
            let _ = this.update(cx, |s, cx| {
                s.export_samples = None;
                s.notice = Some(notice);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub fn project_controls(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let file = self
            .path
            .as_deref()
            .and_then(|p| p.file_name())
            .map_or("Untitled".into(), |n| n.to_string_lossy().into_owned());
        let path = self.path.as_ref().map_or_else(
            || "New project".to_owned(),
            |path| path.display().to_string(),
        );
        let is_busy = self.file_job.is_some();
        let status = match self.file_job {
            Some(files::Job::Loading) => "Loading…",
            Some(files::Job::Saving { .. }) => "Saving…",
            None if self.project() != self.saved => "Unsaved",
            None if self.path.is_some() => "Saved",
            None => "",
        };
        let mut body = stack()
            .child(
                row()
                    .child(
                        div()
                            .id("project-name")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(file)
                            .tooltip(move |w, cx| {
                                gpui::component::tooltip::Tooltip::new(path.clone()).build(w, cx)
                            }),
                    )
                    .child(div().text_color(rgb(MUTED)).child(status)),
            )
            .child(
                row()
                    .child(
                        action("New")
                            .disabled(is_busy)
                            .flex_1()
                            .tooltip("Ctrl+N")
                            .on_click(
                                cx.listener(|s, _, w, cx| s.request(files::Action::New, w, cx)),
                            ),
                    )
                    .child(
                        action("Open")
                            .disabled(is_busy)
                            .flex_1()
                            .tooltip("Ctrl+O")
                            .on_click(cx.listener(|s, _, w, cx| s.open(w, cx))),
                    )
                    .child(
                        action("Save")
                            .disabled(is_busy)
                            .flex_1()
                            .tooltip("Ctrl+S")
                            .on_click(cx.listener(|s, _, w, cx| s.save(false, w, cx))),
                    )
                    .child(
                        action("Save as")
                            .disabled(is_busy)
                            .flex_1()
                            .tooltip("Ctrl+Shift+S")
                            .on_click(cx.listener(|s, _, w, cx| s.save(true, w, cx))),
                    ),
            );
        if self.app.s.is_study || !self.app.editors[1].shapes().is_empty() {
            let n = self.app.editors[(!self.app.s.is_study) as usize]
                .shapes()
                .len();
            body = body.child(
                Button::new("stage")
                    .xsmall()
                    .ghost()
                    .label(format!("Switch to other object list ({n})"))
                    .tooltip(
                        "Older projects have two object lists. Switching keeps both lists intact.",
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.app.s.is_study = !s.app.s.is_study;
                        s.app.choose(None, false);
                        s.desk.build = Default::default();
                        s.submit(false);
                        cx.notify();
                    })),
            );
        }
        body.child(self.export_controls(cx))
            .child(self.render_controls(w, cx))
    }

    fn export_controls(&self, cx: &mut Context<Self>) -> Div {
        let target = self.app.s.samples;
        let count = self
            .export_samples
            .unwrap_or_else(|| self.settled_samples());
        let is_exporting = self.export_samples.is_some();
        let is_ready = !is_exporting && count == target;
        let action = if is_exporting && count >= target {
            action("Writing PNG…").disabled(true)
        } else if is_exporting {
            action("Cancel export").on_click(cx.listener(|s, _, _, cx| {
                s.submit(false);
                cx.notify();
            }))
        } else {
            action("Export PNG")
                .disabled(!is_ready)
                .tooltip(if is_ready {
                    "Save the unfiltered image in references/"
                } else {
                    "Wait for the viewport to reach the sample target"
                })
                .on_click(cx.listener(|s, _, _, cx| s.start_export(cx)))
        };
        let size = resolution_row(
            "Export",
            "Viewport",
            self.export_size,
            self.app
                .settings
                .camera_extent(self.app.s.camera, self.size, self.export_size),
            !is_exporting,
            cx,
            |s, v, cx| {
                s.export_size = v;
                cx.notify();
            },
        );
        let progress = ProgressBar::new("sample-progress")
            .accessibility_label(if is_exporting {
                "PNG samples"
            } else {
                "Viewport samples"
            })
            .color(rgb(GOLD))
            .xsmall()
            .value(100. * count as f32 / target as f32);
        stack().child(with_help("Export", size)).child(
            row()
                .child(action.w(px(102.)))
                .child(div().flex_1().child(progress))
                .child(
                    div()
                        .text_color(rgb(MUTED))
                        .text_size(px(12.))
                        .child(format!("{count} / {target}")),
                ),
        )
    }

    fn render_controls(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let settings = self.app.settings;
        let is_lens_active =
            self.app.s.camera.pupil_radius() > 0. && !self.app.nav.is_sharp_preview;
        let is_adaptive_available =
            is_lens_active || settings.reuse_for(self.app.s.depth) == Reuse::Off;
        let is_hardware_available = self
            .progress
            .as_ref()
            .is_some_and(|p| p.is_hardware_available);
        let fps = Switch::new("fps")
            .checked(self.is_fps_visible)
            .label("Show FPS")
            .xsmall()
            .color(rgb(GOLD))
            .tooltip("Keep the last frame rate visible after refinement stops.")
            .on_change(cx.listener(|s, v: &bool, _, cx| {
                s.is_fps_visible = *v;
                cx.notify();
            }));
        let viewport = resolution_row(
            "Viewport",
            "Native",
            settings.viewport,
            settings.camera_extent(self.app.s.camera, self.size, Resolution::Automatic),
            true,
            cx,
            |s, v, cx| {
                s.app.settings.viewport = v;
                s.submit(false);
                cx.notify();
            },
        );
        use display::Denoiser;
        let name = |v| match v {
            Denoiser::Off => "Off",
            Denoiser::Spatial => "Spatial",
            Denoiser::Optix => "OptiX AI",
        };
        let is_optix_available = self.progress.as_ref().is_some_and(|p| p.is_optix_available);
        let denoise = dropdown(
            selector("Denoise", name(settings.denoiser)),
            [Denoiser::Off, Denoiser::Spatial, Denoiser::Optix]
                .into_iter()
                .filter(|&v| v != Denoiser::Optix || is_optix_available)
                .map(|v| (name(v).into(), v == settings.denoiser, v)),
            cx,
            |s, v, _, cx| {
                s.app.settings.denoiser = v;
                s.submit(false);
                cx.notify();
            },
        );
        let mut body = stack()
            .child(
                row()
                    .mt(px(3.))
                    .border_t_1()
                    .border_color(rgba(0xffffff20))
                    .pt(px(4.))
                    .justify_between()
                    .child(heading("Rendering"))
                    .child(fps),
            )
            .child(with_help("Viewport", viewport))
            .child(with_help(
                "Denoise",
                row()
                    .child(div().w(px(61.)).child("Denoise"))
                    .child(div().flex_1().child(denoise)),
            ))
            .child(render_switch(
                "Adaptive sampling",
                is_adaptive_available && settings.is_adaptive,
                is_adaptive_available,
                cx,
                |a, v| a.settings.is_adaptive = v,
            ))
            .child(render_switch(
                "Hardware ray tracing",
                is_hardware_available && settings.is_hardware,
                is_hardware_available,
                cx,
                |a, v| a.settings.is_hardware = v,
            ));
        if self.progress.is_some() && !is_hardware_available {
            body = body.child(note("Ray queries unavailable · Using compute"));
        }
        body = body.child(render_switch(
            "Path tracing",
            self.app.s.depth != 0,
            true,
            cx,
            App::path_tracing,
        ));
        if self.app.s.depth == 0 {
            body = body.child(note("Direct light, reflections and glass"));
        } else {
            let methods = [
                (Reuse::Off, "Standard"),
                (Reuse::Path, "ReSTIR PT"),
                (Reuse::Bidirectional, "ReSTIR BDPT"),
                (Reuse::Enhanced, "ReSTIR PT Enhanced"),
            ];
            body = body.child(with_help(
                "Method",
                row().child(div().w(px(61.)).child("Method")).child(
                    div().flex_1().min_w_0().child(dropdown(
                        selector("Method", methods[settings.reuse as usize].1),
                        methods.map(|(v, name)| (name.into(), v == settings.reuse, v)),
                        cx,
                        |s, v, _, cx| {
                            s.app.settings.reuse = v;
                            s.submit(false);
                            cx.notify();
                        },
                    )),
                ),
            ));
            if settings.reuse != Reuse::Off && is_lens_active {
                body = body.child(note("Depth of field uses Standard rendering"));
            } else if settings.reuse != Reuse::Off {
                body = body.child(note(match settings.reuse {
                    Reuse::Enhanced => "Experimental · Reconnects diffuse paths",
                    Reuse::Path => "Experimental · Reuses nearby paths",
                    _ => "Experimental · Traces glass caustics",
                }));
            }
            body = body.child(with_help(
                "Diffuse bounces",
                self.control(
                    Field::Bounces,
                    "Diffuse bounces",
                    self.app.s.depth as f32,
                    [1., 8.],
                    w,
                    cx,
                ),
            ));
        }
        let area = |size| {
            let metres = size as f32 * M;
            let mib = renderer::caustic_bytes(size) as f32 / 1048576.;
            format!("{metres:.2} × {metres:.2} m  ·  {mib:.1} MiB")
        };
        let size = self.app.s.caustic_size;
        let samples = self.control(
            Field::SamplePower,
            "Samples",
            self.app.s.samples.ilog2() as f32,
            [0., scene::MAX_SAMPLE_POWER as f32],
            w,
            cx,
        );
        body.child(with_help(
            "Floor caustics area",
            row().child("Floor caustics area"),
        ))
        .child(dropdown(
            selector("Caustics area", area(size)),
            scene::CAUSTIC_SIZES.map(|v| (area(v), v == size, v)),
            cx,
            |s, v, _, cx| s.edit(cx, |a| a.s.caustic_size = v),
        ))
        .child(with_help("Samples", samples))
    }
}

fn note(text: &'static str) -> Div {
    div().text_size(px(12.)).text_color(rgb(MUTED)).child(text)
}

#[test]
fn direct_light_restores_depth_and_keeps_the_selected_method() {
    let mut a = App::new().unwrap();
    a.s.depth = 6;
    a.settings.reuse = Reuse::Enhanced;
    a.settings.is_adaptive = true;
    a.path_tracing(false);
    assert_eq!(a.s.depth, 0);
    assert!(a.settings.reuse_for(a.s.depth) == Reuse::Off);
    a.path_tracing(true);
    assert_eq!(a.s.depth, 6);
    assert!(a.settings.reuse_for(a.s.depth) == Reuse::Enhanced);
    assert!(a.settings.is_adaptive);
}
