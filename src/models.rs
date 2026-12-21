use crate::{
    rig::{Rig, SavedRig},
    scene::Figure,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use std::collections::{BTreeMap, HashMap};

pub const LABELS: [&str; 4] = ["Female", "Male", "BodyChan", "BodyKun"];

pub struct Models {
    pub data: Vec<u8>,
    pub rigs: HashMap<Figure, Rig>,
    pub labels: Vec<(String, Figure)>,
    pub errors: Vec<String>,
}

impl Models {
    pub fn build(saved: Option<&BTreeMap<String, SavedRig>>, limit: usize) -> Result<Self, String> {
        let mut bank = Self {
            data: include_bytes!("../assets/mannequin.bin").to_vec(),
            rigs: HashMap::new(),
            labels: Vec::new(),
            errors: Vec::new(),
        };
        for name in LABELS {
            let state = saved.and_then(|models| models.get(name));
            if saved.is_some() && state.is_none() {
                continue;
            }
            if let Err(e) = bank.add(name, state, limit) {
                let message = format!("{name}: {e}");
                if saved.is_some() {
                    return Err(message);
                }
                bank.errors.push(message);
            }
        }
        Ok(bank)
    }

    fn add(&mut self, name: &str, state: Option<&SavedRig>, limit: usize) -> Result<(), String> {
        let base = format!("models/{}", name.to_lowercase());
        let is_female = matches!(name, "Female" | "BodyChan");
        let offset = self.data.len() / 16;
        let asset = match state {
            Some(saved) => saved
                .human
                .as_ref()
                .map(|encoded| BASE64_STANDARD.decode(encoded.as_bytes()))
                .transpose()
                .map_err(|_| "Invalid embedded model")?,
            None => match std::fs::read(format!("{base}.lsh")) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            },
        };
        let mut rig = if let Some(bytes) = asset {
            Rig::human(&bytes, offset, is_female)?
        } else {
            if matches!(name, "BodyChan" | "BodyKun") {
                return if state.is_some() {
                    Err("Missing embedded drawing figure".into())
                } else {
                    Ok(())
                };
            }
            let path = format!("{base}.obj");
            let file = match std::fs::File::open(&path) {
                Ok(file) => file,
                Err(e) if state.is_none() && e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(());
                }
                Err(e) => return Err(format!("Requires {path} ({e})")),
            };
            let records = crate::obj::load(&mut std::io::BufReader::new(file), offset)?;
            Rig::new(records, offset, is_female)
        };
        if self.data.len() + rig.records().len() * 16 > limit {
            return Err("Model exceeds GPU buffer limit".into());
        }
        if let Some(state) = state {
            rig.restore(state);
        }
        self.data
            .extend_from_slice(bytemuck::cast_slice(rig.records()));
        let figure = Figure::Local(offset as u32);
        self.rigs.insert(figure, rig);
        self.labels.push((name.to_owned(), figure));
        Ok(())
    }
}
