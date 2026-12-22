use crate::{pose_ui::PRESETS, rig::Rig};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
enum Data {
    Preset(String),
    Custom {
        angles: [glam::Vec3; 15],
        translation: glam::Vec3,
    },
}
impl Data {
    fn capture(rig: &Rig) -> Self {
        Self::Custom {
            angles: rig.angles,
            translation: rig.pose().translation,
        }
    }
    fn apply(&self, rig: &mut Rig) {
        match self {
            Self::Preset(name) => {
                if let Some((_, apply)) = PRESETS.iter().find(|(n, _)| *n == name) {
                    apply(rig)
                }
            }
            Self::Custom {
                angles,
                translation,
            } => {
                let mut pose = rig.pose();
                pose.angles = *angles;
                pose.translation = *translation;
                if pose.is_valid() {
                    rig.restore(&pose)
                }
            }
        }
    }
}
type Entries = Vec<(String, Data)>;
pub struct Library {
    entries: Entries,
    selected: Option<usize>,
    edit: Option<(Option<usize>, String)>,
    path: Option<PathBuf>,
    error: String,
}
impl Library {
    pub fn load() -> Self {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        Self::open(dir.map(|p| p.join("light-studio/poses.json")))
    }
    fn open(path: Option<PathBuf>) -> Self {
        let mut lib = Self {
            entries: PRESETS
                .iter()
                .map(|(s, _)| (s.to_string(), Data::Preset(s.to_string())))
                .collect(),
            selected: None,
            edit: None,
            path,
            error: String::new(),
        };
        if let Some(path) = &lib.path {
            match std::fs::read(path).and_then(|b| Ok(serde_json::from_slice(&b)?)) {
                Ok(entries) => lib.entries = entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    lib.error = format!("Cannot load poses: {e}");
                    lib.path = None;
                }
            }
        } else {
            lib.error = "No settings directory for poses".into()
        }
        lib
    }
    fn save(&mut self, entries: Entries, selected: Option<usize>) {
        let Some(path) = &self.path else { return };
        let write = || -> std::io::Result<()> {
            let dir = path.parent().unwrap();
            std::fs::create_dir_all(dir)?;
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer_pretty(&mut file, &entries)?;
            file.persist(path)?;
            Ok(())
        };
        if let Err(e) = write() {
            self.error = e.to_string();
            return;
        }
        self.entries = entries;
        self.selected = selected;
        self.edit = None;
        self.error.clear();
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, rig: &mut Rig) {
        ui.horizontal(|ui| {
            ui.label("Pose");
            egui::ComboBox::from_id_salt("poses")
                .selected_text(
                    self.selected
                        .map_or("Choose pose", |i| self.entries[i].0.as_str()),
                )
                .show_ui(ui, |ui| {
                    for (i, (name, data)) in self.entries.iter().enumerate() {
                        if ui
                            .selectable_label(self.selected == Some(i), name)
                            .clicked()
                        {
                            data.apply(rig);
                            self.selected = Some(i);
                            self.edit = None;
                        }
                    }
                });
        });
        ui.add_enabled_ui(self.path.is_some(), |ui| {
            ui.horizontal(|ui| {
                if ui.button("+ Add").clicked() {
                    self.edit = Some((None, String::new()));
                }
                if ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Edit"))
                    .clicked()
                    && let Some(i) = self.selected
                {
                    self.edit = Some((Some(i), self.entries[i].0.clone()));
                }
                if ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Delete"))
                    .on_hover_text("Delete from all projects’ pose menus")
                    .clicked()
                    && let Some(i) = self.selected
                {
                    let mut entries = self.entries.clone();
                    entries.remove(i);
                    self.save(entries, None);
                }
            });
            if let Some((index, name)) = &mut self.edit {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Pose name")
                        .desired_width(170.),
                );
                let name = name.trim().to_string();
                let index = *index;
                let valid = !name.is_empty()
                    && !self
                        .entries
                        .iter()
                        .enumerate()
                        .any(|(i, (n, _))| Some(i) != index && *n == name);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(valid, egui::Button::new("Save current pose"))
                        .clicked()
                    {
                        let mut entries = self.entries.clone();
                        let i = index.unwrap_or(entries.len());
                        let entry = (name, Data::capture(rig));
                        if i == entries.len() {
                            entries.push(entry)
                        } else {
                            entries[i] = entry
                        }
                        self.save(entries, Some(i));
                    }
                    if ui.button("Cancel").clicked() {
                        self.edit = None
                    }
                });
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(crate::GOLD, &self.error);
        }
    }
}

#[test]
fn edited_and_deleted_builtins_persist_across_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = Some(dir.path().join("poses.json"));
    let mut library = Library::open(path.clone());
    let mut rigs = crate::models::test_rigs().into_iter();
    let mut source = rigs.next().unwrap();
    source.wave();
    let mut entries = library.entries.clone();
    entries[0] = ("Greeting".into(), Data::capture(&source));
    entries.remove(1);
    library.save(entries, Some(0));
    let saved = Library::open(path);
    assert_eq!(saved.entries.len(), 4);
    assert_eq!(saved.entries[0].0, "Greeting");
    let mut target = rigs.next().unwrap();
    target.material.color = [0.3; 3];
    saved.entries[0].1.apply(&mut target);
    assert_eq!(target.angles, source.angles);
    assert_eq!(target.material.color, [0.3; 3]);
}
