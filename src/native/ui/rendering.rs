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
    row()
        .child(div().flex_shrink_0().child("Resolution"))
        .child(
            div().flex_1().child(dropdown(
                selector(label, choices[current as usize].1)
                    .tooltip(format!("{width} × {height}"))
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
        .child(div().flex_1().child(label))
        .child(
            controls::toggle(
                label,
                label,
                is_checked,
                cx.listener(move |s, v: &bool, _, cx| s.edit(cx, |a| change(a, *v))),
            )
            .disabled(!is_enabled)
            .when(!is_enabled, |d| d.opacity(0.5)),
        )
        .child(controls::setting_tip(TIPS, "Rendering", label))
}

impl App {
    fn path_tracing(&mut self, method: Option<Reuse>) {
        match method {
            Some(reuse) => {
                self.settings.reuse = reuse;
                if self.s.depth == 0 {
                    self.s.depth = self.saved_bounces;
                }
            }
            None if self.s.depth > 0 => {
                self.saved_bounces = self.s.depth;
                self.s.depth = 0;
            }
            None => {}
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
    pub fn project_status(&self) -> &'static str {
        match self.file_job {
            Some(files::Job::Loading) => "Loading…",
            Some(files::Job::Saving { .. }) => "Saving…",
            None if self.project() != self.saved => "Unsaved",
            None if self.path.is_some() => "Saved",
            None => "",
        }
    }
    pub fn project_controls(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_busy = self.file_job.is_some();
        let mut body = stack().child(
            row()
                .child(
                    action("New")
                        .disabled(is_busy)
                        .flex_1()
                        .tooltip("Ctrl+N")
                        .on_click(cx.listener(|s, _, w, cx| s.request(files::Action::New, w, cx))),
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
        let colour = controls::linear_rgb(rgb(accent()).into());
        let appearance =
            stack()
                .child(row().child("Accent colour").child(div().flex_1().child(
                    self.colour_select(
                        controls::ColourTarget::Accent,
                        colour,
                        "Accent colour",
                        w,
                        cx,
                    ),
                )))
                .child(
                    action("Reset window layout").on_click(cx.listener(|s, _, _, cx| {
                        s.desk.reset_layout();
                        cx.notify();
                    })),
                );
        let rendering = self.render_controls(w, cx);
        let export = self.export_controls(w, cx);
        body.child(
            self.desk
                .group("appearance", "Appearance", false, true, appearance, cx),
        )
        .child(
            self.desk
                .group("rendering", "Rendering", false, true, rendering, cx),
        )
        .child(self.desk.group("export", "Export", false, true, export, cx))
    }

    fn export_controls(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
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
            .color(rgb(accent()))
            .xsmall()
            .value(100. * count as f32 / target as f32);
        let samples = self.control(
            Field::SamplePower,
            "Samples",
            self.app.s.samples.ilog2() as f32,
            [0., scene::MAX_SAMPLE_POWER as f32],
            w,
            cx,
        );
        stack()
            .child(with_help("Export", size))
            .child(with_help("Samples", samples))
            .child(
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
        let fps = row()
            .justify_between()
            .child("Show FPS")
            .child(controls::switch_hint(
                "fps-tooltip",
                "Keep the last frame rate visible after refinement stops.",
                controls::toggle(
                    "fps",
                    "Show FPS",
                    self.is_fps_visible,
                    cx.listener(|s, v: &bool, _, cx| {
                        s.is_fps_visible = *v;
                        cx.notify();
                    }),
                ),
            ));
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
            Denoiser::Guided => "Guided",
            Denoiser::Optix => "OptiX AI",
        };
        let is_optix_available = self.progress.as_ref().is_some_and(|p| p.is_optix_available);
        let denoise = dropdown(
            selector("Denoise", name(settings.denoiser)),
            [
                Denoiser::Off,
                Denoiser::Guided,
                Denoiser::Spatial,
                Denoiser::Optix,
            ]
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
        let viewport = stack()
            .child(with_help("Viewport", viewport))
            .child(with_help(
                "Denoise",
                row()
                    .child(div().w(px(61.)).child("Denoise"))
                    .child(div().flex_1().child(denoise)),
            ))
            .child(fps);
        let viewport = self
            .desk
            .group("viewport", "Viewport", true, true, viewport, cx);
        let mut body = stack()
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
        let choices = [
            (None, "Off"),
            (Some(Reuse::Off), "Fast"),
            (Some(Reuse::Bidirectional), "Accurate"),
        ];
        let selected = (self.app.s.depth > 0).then_some(settings.reuse);
        let label = choices
            .iter()
            .find(|(mode, _)| *mode == selected)
            .map(|(_, label)| *label)
            .unwrap_or(match settings.reuse {
                Reuse::Path => "ReSTIR PT",
                Reuse::Enhanced => "ReSTIR PT Enhanced",
                Reuse::Unified => "Unified",
                _ => "Experimental",
            });
        body = body.child(with_help(
            "Path tracing",
            row().child(div().flex_1().min_w_0().child(dropdown(
                selector("Path tracing", label),
                choices.map(|(mode, name)| (name.into(), mode == selected, mode)),
                cx,
                |s, mode, _, cx| s.edit(cx, |a| a.path_tracing(mode)),
            ))),
        ));
        if self.app.s.depth == 0 {
            body = body.child(note("Direct light, reflections and glass"));
        } else {
            if settings.reuse != Reuse::Off && is_lens_active {
                body = body.child(note("Depth of field uses Fast rendering"));
            } else if settings.reuse == Reuse::Bidirectional {
                body = body.child(note("Traces light through glass · Higher GPU cost"));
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
        let body = body
            .child(with_help(
                "Floor caustics area",
                row().child("Floor caustics area"),
            ))
            .child(dropdown(
                selector("Caustics area", area(size)),
                scene::CAUSTIC_SIZES.map(|v| (area(v), v == size, v)),
                cx,
                |s, v, _, cx| s.edit(cx, |a| a.s.caustic_size = v),
            ));
        stack().child(viewport).child(self.desk.group(
            "tracing",
            "Path tracing",
            true,
            true,
            body,
            cx,
        ))
    }
}

fn note(text: &'static str) -> Div {
    div().text_size(px(12.)).text_color(rgb(MUTED)).child(text)
}

#[test]
fn tracing_preserves_bounces_and_applies_the_selected_method() {
    let mut a = App::new().unwrap();
    a.s.depth = 6;
    a.settings.is_adaptive = true;
    for method in [Reuse::Bidirectional, Reuse::Off] {
        a.path_tracing(None);
        a.path_tracing(None);
        assert_eq!(a.s.depth, 0);
        assert!(a.settings.reuse_for(a.s.depth) == Reuse::Off);
        a.path_tracing(Some(method));
        assert_eq!(a.s.depth, 6);
        assert!(a.settings.reuse_for(a.s.depth) == method);
        assert!(a.settings.is_adaptive);
    }
}
