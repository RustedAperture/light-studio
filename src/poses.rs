use crate::rig::{Pose, Rig};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Data {
    Preset(String),
    Custom {
        angles: [glam::Vec3; 15],
        translation: glam::Vec3,
    },
}
impl Data {
    pub(crate) fn apply(&self, rig: &mut Rig) {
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
    pub(crate) entries: Entries,
    pub(crate) selected: Option<usize>,
    pub(crate) edit: Option<(Option<usize>, String)>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) error: String,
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
    pub(crate) fn is_name_available(&self, index: Option<usize>, name: &str) -> bool {
        let name = name.trim();
        !name.is_empty()
            && index.is_none_or(|i| i < self.entries.len())
            && !self
                .entries
                .iter()
                .enumerate()
                .any(|(i, (n, _))| Some(i) != index && n.trim() == name)
    }
    pub(crate) fn save_pose(&mut self, index: Option<usize>, name: &str, pose: &Pose) -> bool {
        if self.path.is_none() || !self.is_name_available(index, name) {
            return false;
        }
        let entry = (
            name.trim().to_owned(),
            Data::Custom {
                angles: pose.angles,
                translation: pose.translation,
            },
        );
        let mut entries = self.entries.clone();
        let i = index.unwrap_or(entries.len());
        if i == entries.len() {
            entries.push(entry);
        } else {
            entries[i] = entry;
        }
        self.save(entries, Some(i));
        self.error.is_empty()
    }
    pub(crate) fn save(&mut self, entries: Entries, selected: Option<usize>) {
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
}

#[test]
fn pose_names_are_unique_after_trimming_and_invalid_edits_keep_the_saved_pose() {
    let dir = tempfile::tempdir().unwrap();
    let path = Some(dir.path().join("poses.json"));
    let mut library = Library::open(path.clone());
    let mut pose = Pose::default();
    let i = library.entries.len();
    assert!(library.save_pose(None, " Greeting ", &pose));
    pose.angles[3].x = 30.;
    assert!(library.save_pose(Some(i), "Greeting", &pose));
    for (target, name) in [
        (None, " Greeting"),
        (Some(i), "  "),
        (Some(i), "Wave "),
        (Some(i + 1), "Other"),
    ] {
        assert!(!library.save_pose(target, name, &Pose::default()));
    }
    let saved = Library::open(path);
    assert_eq!(saved.entries.len(), i + 1);
    let (name, Data::Custom { angles, .. }) = &saved.entries[i] else {
        panic!()
    };
    assert_eq!(name, "Greeting");
    assert_eq!(angles[3].x, 30.);
}

#[test]
fn edited_and_deleted_builtins_persist_across_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = Some(dir.path().join("poses.json"));
    let mut library = Library::open(path.clone());
    let mut rigs = crate::models::test_rigs().into_iter();
    let mut source = rigs.next().unwrap();
    source.wave();
    assert!(library.save_pose(Some(0), " Greeting ", &source.pose()));
    let mut entries = library.entries.clone();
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
type Preset = (&'static str, fn(&mut Rig));
pub const PRESETS: [Preset; 5] = [
    ("T-pose", Rig::reset_pose),
    ("Wave", Rig::wave),
    ("Seated", Rig::seated),
    ("Balance", Rig::balance),
    ("Spear", Rig::spear),
];

impl Rig {
    pub fn wave(&mut self) {
        self.reset_pose();
        self.angles[3] = glam::Vec3::new(-20., 65., 77.);
        self.angles[4].x = -94.;
        self.angles[9].z = -18.;
        self.angles[10].x = -28.;
        self.angles[12].x = -30.;
        self.angles[13].x = 52.;
        self.angles[2].z = -8.;
    }
}
