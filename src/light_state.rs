use crate::lighting::{Lamp, LampOrbit, Lighting, MAX_LAMPS};
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Selection {
    Sun,
    Sky,
    Lamp(usize),
}

#[derive(Clone)]
pub struct LightEditor {
    pub(crate) selected: Selection,
    pub(crate) additional: Vec<usize>,
    pub(crate) is_aiming: bool,
    pub(crate) orbit: Option<LampOrbit>,
    pub(crate) error: String,
}

impl Default for LightEditor {
    fn default() -> Self {
        Self {
            selected: Selection::Lamp(0),
            additional: vec![],
            is_aiming: false,
            orbit: None,
            error: String::new(),
        }
    }
}

impl LightEditor {
    pub fn title(&self, lights: &Lighting) -> String {
        match self.selected {
            Selection::Sun => "Sun".into(),
            Selection::Sky => "Sky".into(),
            Selection::Lamp(i) => lights.lamps[i].label(i),
        }
    }

    pub fn select_sky(&mut self) {
        self.select(Selection::Sky);
    }
    pub fn for_scene(lights: &Lighting) -> Self {
        let mut ui = Self::default();
        if lights.lamps.is_empty() {
            ui.selected = Selection::Sun;
        }
        ui
    }

    pub(crate) fn select(&mut self, selection: Selection) {
        self.additional.clear();
        if self.selected != selection {
            self.selected = selection;
            self.orbit = None;
            self.is_aiming = false;
            self.error.clear();
        }
    }

    pub(crate) fn add(&mut self, lights: &mut Lighting, mut lamp: Lamp) {
        let i = lights.lamps.len();
        if i >= MAX_LAMPS {
            return;
        }
        let step = if lamp.position.x > 0. { -0.42 } else { 0.42 };
        while lights
            .lamps
            .iter()
            .any(|l| l.position.distance(lamp.position) < 0.15)
        {
            lamp.position.x += step;
        }
        lights.lamps.push(lamp);
        self.select(Selection::Lamp(i));
    }

    pub(crate) fn choose(&mut self, next: Selection, is_multi: bool) {
        if is_multi && let (Selection::Lamp(old), Selection::Lamp(i)) = (self.selected, next) {
            if let Some(index) = self.additional.iter().position(|&j| j == i) {
                self.additional.remove(index);
                return;
            }
            let mut others = std::mem::take(&mut self.additional);
            let active = if old == i {
                others.pop().map_or(Selection::Sun, Selection::Lamp)
            } else {
                others.push(old);
                next
            };
            self.select(active);
            self.additional = others;
        } else {
            self.select(next);
        }
    }
    pub(crate) fn delete(&mut self, lights: &mut Lighting) {
        if let Selection::Lamp(i) = self.selected {
            let mut index = 0;
            lights.lamps.retain(|_| {
                let is_selected = index == i || self.additional.contains(&index);
                index += 1;
                !is_selected
            });
            self.select(Selection::Sun);
        }
    }
}

impl Lamp {
    pub fn panel_outlines(
        &self,
        camera: crate::camera::Camera,
        view: emath::Rect,
    ) -> Vec<Vec<emath::Pos2>> {
        let crate::lighting::Emitter::Area {
            is_ring,
            ring_width,
            ..
        } = self.emitter
        else {
            return vec![];
        };
        let (u, v) = self.panel_axes();
        let project = |offset| camera.project(view, self.position + offset).map(|(p, _)| p);
        if is_ring {
            [0.5, 0.5 * (1. - ring_width)]
                .into_iter()
                .filter(|r| *r > 0.)
                .filter_map(|radius| {
                    (0..64)
                        .map(|j| {
                            let (s, c) = (std::f32::consts::TAU * j as f32 / 64.).sin_cos();
                            project(radius * (u * c + v * s))
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .collect()
        } else {
            [-u - v, u - v, u + v, -u + v]
                .into_iter()
                .map(|d| project(d * 0.5))
                .collect::<Option<Vec<_>>>()
                .into_iter()
                .collect()
        }
    }
}
