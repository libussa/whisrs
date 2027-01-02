//! Per-backend model cache. Shared packs load once even when several
//! configured languages use them. A failed load is retried next session.
use crate::config::tinyasr::{resolve, LocalTinyAsrConfig, Pack, LID, PAR, VAD};
use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use std::{
    cell::OnceCell,
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use tinyasr::{lid, Files, Models};

pub(super) struct EngineSet {
    pub settings: LocalTinyAsrConfig,
    pub detector: Option<lid::Model>,
    vad: Vec<u8>,
    para: Vec<u8>,
    dir: PathBuf,
    packs: HashMap<&'static str, OnceCell<Models>>,
}

fn read(dir: &Path, pack: &Pack) -> Result<Vec<u8>> {
    let path = pack.path(dir);
    let mut data = Vec::new();
    GzDecoder::new(
        File::open(&path)
            .with_context(|| format!("Run whisrs setup to install {}", path.display()))?,
    )
    .read_to_end(&mut data)?;
    Ok(data)
}
impl EngineSet {
    pub fn load(dir: PathBuf, settings: LocalTinyAsrConfig) -> Result<Self> {
        let required = settings.required().map_err(anyhow::Error::msg)?;
        let vad = read(&dir, &VAD)?;
        let detector = if required.contains(&&LID) {
            let mut detector =
                lid::Model::from_bytes(&read(&dir, &LID)?).map_err(anyhow::Error::msg)?;
            detector.set_vad(&vad).map_err(anyhow::Error::msg)?;
            detector.set_threads(4);
            Some(detector)
        } else {
            None
        };
        let packs = required
            .into_iter()
            .filter(|p| p.file.ends_with(".tzf.gz"))
            .map(|p| (p.file, OnceCell::new()))
            .collect();
        Ok(Self {
            settings,
            detector,
            vad,
            para: read(&dir, &PAR)?,
            dir,
            packs,
        })
    }
    pub fn model(&self, lang: &str) -> Result<&Models> {
        let (_, pack) = resolve(lang).map_err(anyhow::Error::msg)?;
        let cell = self
            .packs
            .get(pack.file)
            .context("TinyASR language not enabled")?;
        if cell.get().is_none() {
            let mut model = Models::load(Files {
                asr: &read(&self.dir, pack)?,
                vad: &self.vad,
            })
            .map_err(anyhow::Error::msg)?;
            model
                .set_para(Some(&self.para))
                .map_err(anyhow::Error::msg)?;
            model.set_threads(4);
            let _ = cell.set(model);
        }
        Ok(cell.get().unwrap())
    }
}
