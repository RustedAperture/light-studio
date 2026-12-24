use crate::{
    rig::{Rig, SavedRig},
    scene::Figure,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use std::collections::{BTreeMap, HashMap};

pub const BUNDLED: [(&str, &[u8]); 2] = [
    ("BodyChan", include_bytes!("../assets/bodychan.lsh")),
    ("BodyKun", include_bytes!("../assets/bodykun.lsh")),
];

pub const STATIC: [(&str, &str); 2] = [
    ("CG Female", "models/female.obj"),
    ("CG Male", "models/male.obj"),
];

pub type StaticMeshes = HashMap<Figure, std::sync::Arc<[[f32; 4]]>>;
pub fn is_imported(name: &str) -> bool {
    name.starts_with("FBX · ") || name.starts_with("OBJ · ")
}

pub struct Models {
    pub static_sources: BTreeMap<String, SavedRig>,
    pub static_meshes: StaticMeshes,
    pub data: Vec<u8>,
    pub rigs: HashMap<Figure, Rig>,
    pub labels: Vec<(String, Figure)>,
}

impl Models {
    fn add_rig(
        &mut self,
        name: &str,
        mut rig: Rig,
        state: Option<&SavedRig>,
        limit: usize,
    ) -> Result<(), String> {
        let offset = self.data.len() / 16;
        if self.data.len() + rig.records().len() * 16 > limit {
            return Err("Models exceed GPU buffer limit".into());
        }
        if let Some(state) = state {
            rig.restore(&state.pose);
        }
        self.data
            .extend_from_slice(bytemuck::cast_slice(rig.records()));
        let figure = Figure::Local(offset as u32);
        self.rigs.insert(figure, rig);
        self.labels.push((name.to_owned(), figure));
        Ok(())
    }
    fn add_static(
        &mut self,
        name: &str,
        records: Vec<[f32; 4]>,
        limit: usize,
    ) -> Result<(), String> {
        if self.data.len() + records.len() * 16 > limit {
            return Err(format!("{name} exceeds GPU buffer limit"));
        }
        let id = Figure::Static((self.data.len() / 16) as u32);
        self.data.extend_from_slice(bytemuck::cast_slice(&records));
        self.static_meshes.insert(id, records.into());
        self.labels.push((name.into(), id));
        Ok(())
    }
    pub fn stride(&self) -> usize {
        self.rigs
            .values()
            .map(|rig| rig.records().len())
            .chain(self.static_meshes.values().map(|mesh| mesh.len()))
            .max()
            .unwrap()
    }
    pub fn capacity(&self, limit: usize) -> usize {
        let available = limit.min(1 << 28).saturating_sub(self.data.len());
        (1 + available / (16 * self.stride())).min(crate::scene::MAX_FIGURES)
    }

    pub fn build(saved: Option<&BTreeMap<String, SavedRig>>, limit: usize) -> Result<Self, String> {
        let mut bank = Self {
            static_sources: BTreeMap::new(),
            data: Vec::new(),
            rigs: HashMap::new(),
            static_meshes: HashMap::new(),
            labels: Vec::new(),
        };
        for (name, asset) in BUNDLED {
            let state = saved.and_then(|rigs| rigs.get(name));
            let embedded = state
                .map(|r| BASE64_STANDARD.decode(r.human.as_bytes()))
                .transpose()
                .map_err(|_| format!("Invalid embedded {name} model"))?;
            let offset = bank.data.len() / 16;
            let rig = Rig::human(
                embedded.as_deref().unwrap_or(asset),
                offset,
                name == "BodyChan",
            )?;
            bank.add_rig(name, rig, state, limit)?;
        }
        for (name, state) in saved.into_iter().flatten().filter(|(n, _)| is_imported(n)) {
            use crate::rig::{bvh, fbx};
            let bytes = BASE64_STANDARD
                .decode(state.human.as_bytes())
                .map_err(|_| format!("Invalid embedded {name} model"))?;
            let offset = bank.data.len() / 16;
            let imported = if name.starts_with("OBJ · ") {
                fbx::Imported::Static(bvh::load_obj(&mut bytes.as_slice(), offset, false)?)
            } else {
                fbx::load(&bytes, offset)?
            };
            match imported {
                fbx::Imported::Rigged(rig) => bank.add_rig(name, *rig, Some(state), limit)?,
                fbx::Imported::Static(records) => {
                    bank.add_static(name, records, limit)?;
                    bank.static_sources.insert(name.to_string(), state.clone());
                }
            }
        }
        for (name, path) in STATIC {
            let offset = bank.data.len() / 16;
            let file = match std::fs::File::open(path) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    eprintln!("{path}: {e}");
                    continue;
                }
            };
            let records = match crate::rig::bvh::load(&mut std::io::BufReader::new(file), offset) {
                Ok(records) => records,
                Err(e) => {
                    eprintln!("{path}: {e}");
                    continue;
                }
            };
            if let Err(e) = bank.add_static(name, records, limit) {
                eprintln!("{e}");
            }
        }
        Ok(bank)
    }
}

#[cfg(test)]
pub fn test_rigs() -> impl Iterator<Item = Rig> {
    BUNDLED
        .into_iter()
        .map(|(name, data)| Rig::human(data, 0, name == "BodyChan").unwrap())
}

#[test]
fn bundled_figures_reopen_with_independent_poses() {
    let mut bank = Models::build(None, 128 << 20).unwrap();
    assert_eq!(bank.labels[0].0, "BodyChan");
    assert_eq!(bank.labels[1].0, "BodyKun");
    let kun = bank.labels[1].1;
    bank.rigs.get_mut(&kun).unwrap().balance();
    let saved = bank
        .labels
        .iter()
        .filter_map(|(name, id)| bank.rigs.get(id).map(|rig| (name.clone(), rig.snapshot())))
        .collect();
    let restored = Models::build(Some(&saved), 128 << 20).unwrap();
    for (name, id) in restored
        .labels
        .into_iter()
        .filter(|(_, id)| restored.rigs.contains_key(id))
    {
        assert!(restored.rigs[&id].snapshot() == saved[&name]);
    }
    assert_ne!(saved["BodyKun"].pose.angles, saved["BodyChan"].pose.angles);
}
