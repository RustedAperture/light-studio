use super::*;
use emath::{Pos2, Rect, Vec2, pos2, vec2};
use gpui::{CursorStyle, component::scroll::ScrollableElement};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Scene,
    Lights,
    Materials,
    Camera,
    Builder,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum Panel {
    Project,
    Scene,
    Objects,
    Environment,
    Lights,
    Lighting,
    Surfaces,
    Material,
    Views,
    Camera,
    Builder,
    Snap,
}
use Panel::*;
impl Panel {
    fn title(self) -> &'static str {
        match self {
            Scene => "Scene",
            Objects => "Objects",
            Environment => "Object Properties",
            Lights => "Lights",
            Lighting => "Lighting",
            Surfaces => "Surfaces",
            Material => "Material",
            Views => "Saved views",
            Camera => "Camera",
            Builder => "Builder",
            Snap => "Snap",
            Project => "Project",
        }
    }
    fn width(self) -> f32 {
        match self {
            Lighting | Environment | Material | Camera | Project => 260.,
            Snap | Objects => 221.,
            _ => 203.,
        }
    }
    fn min_width(self) -> f32 {
        match self {
            Environment | Lighting | Material | Camera | Project => 240.,
            Builder | Snap | Views => 196.,
            _ => 176.,
        }
    }
    fn left(self) -> bool {
        matches!(self, Project | Scene | Lights | Surfaces | Views | Builder)
    }
}
impl Tab {
    fn panels(self) -> &'static [Panel] {
        match self {
            Self::Scene => &[Scene, Environment],
            Self::Lights => &[Lights, Lighting],
            Self::Materials => &[Surfaces, Material],
            Self::Camera => &[Views, Camera],
            Self::Builder => &[Builder, Snap, Objects],
        }
    }
}
#[derive(Default)]
struct Floating {
    position: Option<Pos2>,
    size: Option<Vec2>,
    is_pinned: bool,
    is_closed: bool,
    measured: Rc<Cell<Option<Rect>>>,
}
#[derive(Default)]
pub struct Desk {
    pub gizmo: gizmo::Toolbar,
    panels: HashMap<Panel, Floating>,
    visible: Vec<Panel>,
    screen: Option<Rect>,
    front: Option<Panel>,
    pub text: Option<(Entry, Entity<gpui::component::input::InputState>)>,
    pub folds: HashMap<&'static str, bool>,
    pub is_posing: bool,
    pub is_hand_posing: bool,
    pub joint: usize,
    pub(super) pose_target: Option<(usize, String)>,
    pub pose_draft: Option<pose_panel::Draft>,
    pub camera: Option<camera::Camera>,
    pub build: room_tools::Building,
    pub surfaces: surfaces::Inspector,
    pub colours:
        HashMap<controls::ColourTarget, Entity<gpui::component::color_picker::ColorPickerState>>,
    pub view_name: Option<Entity<gpui::component::input::InputState>>,
    pub is_project_open: bool,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Preferences {
    accent: Option<u32>,
    windows: HashMap<Panel, WindowLayout>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct WindowLayout {
    position: Option<[f32; 2]>,
    size: Option<[f32; 2]>,
}
impl Desk {
    fn file() -> Option<std::path::PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
            })
            .map(|dir| dir.join("light-studio/settings.json"))
    }
    pub fn load() -> Self {
        Self::file().map_or_else(Self::default, |p| Self::read_layout(&p))
    }
    fn read_layout(path: &std::path::Path) -> Self {
        let mut desk = Self::default();
        let Some(data) = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Preferences>(&bytes).ok())
        else {
            return desk;
        };
        if let Some(value) = data.accent {
            ACCENT.set(value & 0xffffff);
        }
        for (key, panel) in data.windows {
            let state = desk.panels.entry(key).or_default();
            state.position = panel.position.map(|[x, y]| pos2(x, y));
            state.size = panel
                .size
                .map(|[x, y]| vec2(x.max(key.min_width()), y.max(85.)));
        }
        desk
    }
    pub fn save_layout(&self) {
        let Some(path) = Self::file() else { return };
        if let Err(error) = self.write_layout(&path) {
            eprintln!("Saving window layout failed: {error}");
        }
    }
    fn write_layout(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let windows = self
            .panels
            .iter()
            .filter(|(_, p)| p.position.is_some() || p.size.is_some())
            .map(|(&key, p)| {
                (
                    key,
                    WindowLayout {
                        position: p.position.map(|v| [v.x, v.y]),
                        size: p.size.map(|v| [v.x, v.y]),
                    },
                )
            })
            .collect();
        let data = Preferences {
            accent: Some(accent()),
            windows,
        };
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut temp, &data)?;
        temp.persist(path)?;
        Ok(())
    }
    pub fn reset_layout(&mut self) {
        self.panels.clear();
        self.front = None;
        self.gizmo.position = None;
        self.save_layout();
    }
}
pub struct PanelDrag {
    panel: Panel,
    origin: Pos2,
    bounds: Rect,
    edge: [i8; 2],
}
fn rail() -> Rect {
    Rect::from_min_size(pos2(12., 12.), vec2(42., 217.))
}
impl Desk {
    pub fn panel_bounds(&self, key: Panel) -> Option<Rect> {
        self.panels.get(&key)?.measured.get()
    }
    pub fn enter_builder(&mut self, app: &mut App) {
        app.tab = Tab::Builder;
        app.pane = None;
        self.camera = Some(app.s.camera);
        app.s.camera = super::scene_panel::builder_camera(&app.s);
    }
    pub fn move_panel(&mut self, grab: &PanelDrag, p: Pos2) {
        let Some(screen) = self.screen else { return };
        let delta = p - grab.origin;
        let mut rect = grab.bounds;
        let others = self
            .visible
            .iter()
            .filter(|&&k| k != grab.panel)
            .filter_map(|k| self.panels[k].measured.get())
            .chain([rail()]);
        if grab.edge == [0, 0] {
            let pos = crate::alignment::snapped(rect.translate(delta), screen, others);
            rect = Rect::from_min_size(pos, rect.size());
        } else {
            let minimum = vec2(grab.panel.min_width(), 85.);
            for (i, &edge) in grab.edge.iter().enumerate() {
                match edge {
                    -1 => rect.min[i] += delta[i],
                    1 => rect.max[i] += delta[i],
                    _ => {}
                }
            }
            let shift = crate::alignment::snap_shift(rect, screen, others, grab.edge);
            for (i, &edge) in grab.edge.iter().enumerate() {
                match edge {
                    -1 => {
                        rect.min[i] = (rect.min[i] + shift[i])
                            .max(screen.min[i])
                            .min(rect.max[i] - minimum[i])
                    }
                    1 => {
                        rect.max[i] = (rect.max[i] + shift[i])
                            .min(screen.max[i])
                            .max(rect.min[i] + minimum[i])
                    }
                    _ => {}
                }
            }
            self.panels.get_mut(&grab.panel).unwrap().size = Some(rect.size());
        }
        self.panels.get_mut(&grab.panel).unwrap().position = Some(
            rect.min
                .clamp(screen.min, (screen.max - rect.size()).max(screen.min)),
        );
    }
}
pub fn icon(name: &'static str, size: f32) -> gpui::component::Icon {
    gpui::component::Icon::empty()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
}
pub fn icon_button(name: &'static str, label: &'static str, is_on: bool) -> Button {
    Button::new(label)
        .ghost()
        .xsmall()
        .compact()
        .icon(
            gpui::component::Icon::empty()
                .path(format!("icons/{name}.svg"))
                .size(px(12.)),
        )
        .accessibility_label(label)
        .tooltip(label)
        .aria_selected(is_on)
        .size(px(20.))
        .p_0()
        .text_color(rgb(if is_on { accent() } else { MUTED }))
}
pub fn action(name: &'static str) -> Button {
    Button::new(name)
        .label(name)
        .xsmall()
        .h(px(26.))
        .px(px(6.))
        .rounded(px(6.))
        .bg(rgb(0x343437))
}
pub fn heading(name: &'static str) -> Div {
    div()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(accent()))
        .child(name)
}
pub fn choice(id: (&'static str, usize), name: String, is_selected: bool) -> Button {
    Button::new(id)
        .ghost()
        .label(name)
        .xsmall()
        .aria_selected(is_selected)
        .flex_1()
        .min_w_0()
        .h(px(25.))
        .px(px(4.))
        .rounded(px(6.))
        .when(is_selected, |b| b.bg(highlight()).text_color(rgb(accent())))
}
impl Studio {
    pub fn switch_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.desk.is_project_open = self.desk.panels.get(&Project).is_some_and(|p| p.is_pinned);
        let previous = self.app.tab;
        self.app.tab = tab;
        if previous == Tab::Builder && tab != Tab::Builder {
            self.desk.build = Default::default();
            self.app.s.camera = self.desk.camera.take().unwrap_or_default();
            self.submit(false);
        }
        if tab == Tab::Builder && previous != Tab::Builder {
            self.desk.enter_builder(&mut self.app);
            self.submit(false);
        }
        self.desk.front = None;
        for &key in tab.panels() {
            self.desk.panels.entry(key).or_default().is_closed = false;
        }
        cx.notify();
    }
    pub fn delete(&mut self, cx: &mut Context<Self>) {
        if self.desk.build.detail.is_some() {
            self.delete_opening(cx);
            return;
        }
        match self.app.tab {
            Tab::Lights => self.edit(cx, |a| a.lights.delete(&mut a.s.lighting)),
            Tab::Builder
                if matches!(
                    self.desk.build.tool,
                    room_tools::Tool::Floor | room_tools::Tool::Wall
                ) || self.desk.build.wall.is_some() =>
            {
                self.delete_part(cx)
            }
            Tab::Scene | Tab::Builder => self.edit(cx, App::remove_selected),
            _ => {}
        }
    }
    fn start_panel(
        &mut self,
        key: Panel,
        edge: [i8; 2],
        event: &gpui::MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let state = &self.desk.panels[&key];
        if !state.is_pinned
            && let Some(bounds) = state.measured.get()
        {
            self.drag = Some(Drag::Panel(PanelDrag {
                panel: key,
                origin: input::position(event.position),
                bounds,
                edge,
            }));
            self.desk.front = Some(key);
            cx.notify();
        }
        cx.stop_propagation();
    }
    fn floating(
        &mut self,
        key: Panel,
        name: String,
        body: Div,
        screen: Rect,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let left = key.left();
        let compact = screen.width() < 900.;
        let is_above = |k: Panel| {
            let p = &self.desk.panels[&k];
            let stacks = match key {
                Objects => k == Snap && p.position.is_none(),
                _ => false,
            };
            stacks || (k != key && k.left() == left && p.is_pinned)
        };
        let stack_top = self
            .desk
            .visible
            .iter()
            .filter(|&&k| is_above(k))
            .filter_map(|k| self.desk.panels[k].measured.get())
            .map(|r| r.max.y + 8.)
            .fold(12., f32::max);
        let state = self.desk.panels.entry(key).or_default();
        let is_pinned = state.is_pinned;
        let width = state
            .size
            .map_or_else(
                || {
                    if compact {
                        key.width().min(key.min_width().max(240.))
                    } else {
                        key.width()
                    }
                },
                |s| s.x,
            )
            .min(screen.width() - 16.);
        let narrow = compact && !left && key != Snap && key != Objects && state.position.is_none();
        let y = if narrow {
            // Reserve space for the three joint axes, reset controls and inline validation.
            let height = (screen.height() * 0.5).max(if key == Environment { 342. } else { 0. });
            (screen.height() - height).max(stack_top)
        } else if is_pinned {
            12.
        } else {
            stack_top
        };
        let x = if left {
            rail().right() + 8.
        } else {
            screen.width() - width - 12.
        };
        let pos = state.position.unwrap_or(pos2(x, y));
        let max_y = (screen.height() - 90.).max(0.);
        let top = pos.y.clamp(0., max_y);
        let bottom = screen.height() - 10.;
        let height = state
            .size
            .map_or(screen.height(), |s| s.y)
            .min((bottom - top).max(80.));
        let measured = state.measured.clone();
        let header = row()
            .relative()
            .h(px(39.))
            .ml(px(-10.))
            .pl(px(10.))
            .pr(px(10.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgba(0xffffff20))
            .child(
                row()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .when(!is_pinned, |d| d.cursor(CursorStyle::OpenHand))
                    .child(heading(key.title()).text_size(px(if key == Environment {
                        12.
                    } else {
                        14.
                    })))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e, _, cx| s.start_panel(key, [0, 0], e, cx)),
                    ),
            )
            .child(
                row()
                    .gap(px(1.))
                    .child(
                        icon_button("pin", "Pin window", is_pinned).on_click(cx.listener(
                            move |s, _, _, cx| {
                                let p = s.desk.panels.get_mut(&key).unwrap();
                                p.is_pinned = !p.is_pinned;
                                if let Some(r) = p.measured.get() {
                                    p.position = Some(r.min);
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        icon_button("x", "Close window", false).on_click(cx.listener(
                            move |s, _, _, cx| {
                                let p = s.desk.panels.get_mut(&key).unwrap();
                                p.is_closed = true;
                                if key == Project {
                                    s.desk.is_project_open = false;
                                }
                                p.is_pinned = false;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .when(!name.is_empty(), |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(if key == Environment { 123. } else { 71. }))
                        .right(px(if key == Environment { 48. } else { 71. }))
                        .truncate()
                        .text_center()
                        .when(key == Environment, |d| d.text_size(px(11.)))
                        .text_color(rgb(MUTED))
                        .child(name),
                )
            });
        let mut frame = panel()
            .id(key.title())
            .gap(px(if key == Material { 0. } else { 4. }))
            .pl(px(10.))
            .pr_0()
            .pt_0()
            .pb(px(10.))
            .top(px(top))
            .left(px(pos.x.clamp(0., screen.width() - width)))
            .w(px(width))
            .max_h(px(height))
            .when(state.size.is_some(), |d| d.h(px(height)))
            .child(
                gpui::canvas(
                    move |bounds, w, cx| {
                        let p = input::position(bounds.origin);
                        let rect = Rect::from_min_size(
                            p,
                            vec2(bounds.size.width.into(), bounds.size.height.into()),
                        );
                        if measured.replace(Some(rect)) != Some(rect) && key == Snap {
                            w.defer(cx, |w, _| w.refresh());
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(header)
            .child(
                div()
                    .min_h_0()
                    .pr(px(12.))
                    .child(body)
                    .overflow_y_scrollbar(),
            );
        if !is_pinned {
            for edge in [[-1, 0], [1, 0], [0, -1], [0, 1]] {
                let handle = div()
                    .absolute()
                    .when(edge[0] != 0, |d| {
                        d.top_0()
                            .h_full()
                            .w(px(5.))
                            .cursor(CursorStyle::ResizeLeftRight)
                    })
                    .when(edge[1] != 0, |d| {
                        d.left_0()
                            .w_full()
                            .h(px(5.))
                            .cursor(CursorStyle::ResizeUpDown)
                    })
                    .when(edge[0] < 0, |d| d.left_0())
                    .when(edge[0] > 0, |d| d.right_0())
                    .when(edge[1] < 0, |d| d.top_0())
                    .when(edge[1] > 0, |d| d.bottom_0())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e, _, cx| s.start_panel(key, edge, e, cx)),
                    );
                frame = frame.child(handle);
            }
        }
        frame
    }
    pub fn workspace(
        &mut self,
        mut root: Div,
        screen: Rect,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut tabs = panel().left(px(12.)).top(px(12.)).p(px(4.)).gap(px(3.));
        for (tab, image, label) in [
            (Tab::Builder, "hammer", "Builder"),
            (Tab::Scene, "box", "Scene"),
            (Tab::Lights, "sun", "Lighting"),
            (Tab::Materials, "layers", "Materials"),
            (Tab::Camera, "camera", "Camera"),
        ] {
            let active = self.app.tab == tab && !self.desk.is_project_open;
            tabs = tabs.child(
                icon_button(image, label, active)
                    .small()
                    .icon(icon(image, 21.))
                    .size(px(32.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if active { rgb(accent()) } else { rgba(0) })
                    .when(active, |d| d.bg(highlight()).text_color(rgb(accent())))
                    .on_click(cx.listener(move |s, _, _, cx| s.switch_tab(tab, cx))),
            );
        }
        root = root.child(
            tabs.child(
                icon_button(
                    "folder-open",
                    "Project, rendering and export",
                    self.desk.is_project_open,
                )
                .icon(icon("folder-open", 21.))
                .rounded(px(5.))
                .border_1()
                .border_color(if self.desk.is_project_open {
                    rgb(accent())
                } else {
                    rgba(0)
                })
                .when(self.desk.is_project_open, |b| b.bg(highlight()))
                .size(px(32.))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.desk.is_project_open = !s.desk.is_project_open;
                    let state = s.desk.panels.entry(Project).or_default();
                    state.is_closed = !s.desk.is_project_open;
                    if state.is_closed {
                        state.is_pinned = false;
                    }
                    s.desk.front = Some(Project);
                    cx.notify();
                })),
            ),
        );
        self.desk.screen = Some(screen);
        let mut visible = if self.desk.build.detail.is_some() {
            vec![Builder, Snap]
        } else {
            self.app.tab.panels().to_vec()
        };
        if self.desk.is_project_open {
            if !self.desk.panels.get(&Project).is_some_and(|p| p.is_pinned) {
                visible.clear();
            }
            visible.push(Project);
        }
        visible.retain(|key| !self.desk.panels.entry(*key).or_default().is_closed);
        for (&key, p) in &self.desk.panels {
            if p.is_pinned && !visible.contains(&key) {
                visible.push(key);
            }
        }
        visible.sort_by_key(|k| Some(*k) == self.desk.front);
        self.desk.visible = visible.clone();
        for key in visible {
            let mut name = String::new();
            let body = match key {
                Project => {
                    name = self.project_status().into();
                    self.project_controls(w, cx)
                }
                Lights => self.light_list(cx),
                Lighting => {
                    name = self.app.lights.title(&self.app.s.lighting);
                    self.lighting(w, cx).child(controls::guide(
                        &self.desk,
                        "layout-guide",
                        controls::LIGHT,
                        cx,
                    ))
                }
                Scene | Objects | Surfaces => self.object_list(key, cx),
                Environment => {
                    if let Some(&item) = self.app.selection.last() {
                        name = scene_panel::item_name(&self.app, item);
                    }
                    self.environment(w, cx)
                }
                Camera | Views if self.app.tab == Tab::Builder => controls::stack().child(
                    action("Return to camera")
                        .on_click(cx.listener(|s, _, _, cx| s.switch_tab(Tab::Camera, cx))),
                ),
                Camera => {
                    if let Some((view, _)) = self
                        .app
                        .nav
                        .views
                        .iter()
                        .find(|(_, c)| *c == self.app.s.camera)
                    {
                        name = view.clone();
                    }
                    self.camera_controls(w, cx)
                }
                Views => self.views(w, cx),
                Material => {
                    name = self.app.surface_title();
                    self.material_controls(w, cx)
                }
                Builder if self.desk.build.detail.is_some() => {
                    let detail = self.wall_controls(cx);
                    self.desk
                        .group("wall-detail", "Wall detail", false, true, detail, cx)
                }
                Builder if self.app.tab != Tab::Builder => {
                    controls::stack().child("Select Builder to edit the room.")
                }
                Builder => self.builder(w, cx),
                Snap => self.snap(cx),
            };
            root = root.child(self.floating(key, name, body, screen, cx));
        }
        root
    }
}

#[test]
fn saved_windows_restore_geometry_and_clamp_obsolete_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut desk = Desk::default();
    let state = desk.panels.entry(Material).or_default();
    state.position = Some(pos2(180., 45.));
    state.size = Some(vec2(307., 400.));
    desk.panels.entry(Scene).or_default().size = Some(vec2(50., 60.));
    desk.write_layout(&path).unwrap();
    let restored = Desk::read_layout(&path);
    assert_eq!(restored.panels[&Material].position, Some(pos2(180., 45.)));
    assert_eq!(restored.panels[&Material].size, Some(vec2(307., 400.)));
    assert_eq!(
        restored.panels[&Scene].size,
        Some(vec2(Scene.min_width(), 85.))
    );
}
