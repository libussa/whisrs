use crate::Result;
use flate2::read::GzDecoder;
use serde::Deserialize;
use std::{
    cell::OnceCell,
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use tinyasr::{Files, Models, lid};

#[derive(Deserialize)]
struct Entry {
    languages: Vec<String>,
    model: String,
    version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    tinyasr: Settings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    languages: Vec<String>,
    default_language: Option<String>,
    #[serde(default = "enabled")]
    auto_detect: bool,
    #[serde(default = "enabled")]
    second_pass: bool,
}
fn enabled() -> bool {
    true
}

fn key(code: &str) -> String {
    code.trim().to_ascii_lowercase().replace('_', "-")
}

fn resolve(code: &str, catalog: &[Entry]) -> Result<(String, String)> {
    let code = key(code);
    let mut best = None;
    for entry in catalog {
        if entry.version > tinyasr::version() || !entry.model.ends_with(".tzf.gz") {
            continue;
        }
        for lang in &entry.languages {
            let name = key(lang);
            let exact = name == code;
            if !exact && name.split('-').next() != Some(code.as_str()) {
                continue;
            }
            let rank = (exact, entry.version);
            if best.as_ref().is_none_or(|(old, _, _)| rank > *old) {
                best = Some((rank, lang, entry.model.rsplit('/').next().unwrap()));
            }
        }
    }
    let (_, lang, file) = best.ok_or_else(|| format!("unsupported language: {code}"))?;
    Ok((lang.clone(), file.to_owned()))
}

struct Pack {
    path: PathBuf,
    model: OnceCell<Models>,
}

pub struct EngineSet {
    pub languages: Vec<String>,
    pub default: String,
    pub detector: Option<lid::Model>,
    pub second_pass: bool,
    vad: Vec<u8>,
    packs: HashMap<String, Pack>,
    files: HashMap<String, String>,
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    GzDecoder::new(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?)
        .read_to_end(&mut data)?;
    Ok(data)
}

impl EngineSet {
    pub fn load(dir: &Path, config: &str) -> Result<Self> {
        let Config { tinyasr: settings } = toml::from_str(config)?;
        let catalog: Vec<Entry> = serde_json::from_str(include_str!("../tinyasr/models.json"))?;
        let mut languages = Vec::new();
        let mut files = HashMap::new();
        let mut packs = HashMap::new();
        let mut missing = Vec::new();
        for code in &settings.languages {
            let (lang, file) = resolve(code, &catalog)?;
            if files.insert(lang.clone(), file.clone()).is_some() {
                return Err(format!("duplicate language: {lang}").into());
            }
            languages.push(lang);
            packs.entry(file.clone()).or_insert_with(|| {
                let path = dir.join(&file);
                if !path.is_file() {
                    missing.push(file)
                }
                Pack {
                    path,
                    model: OnceCell::new(),
                }
            });
        }
        let first = languages.first().ok_or("languages cannot be empty")?;
        let default = match settings.default_language {
            Some(code) => resolve(&code, &catalog)?.0,
            None => first.clone(),
        };
        if !files.contains_key(&default) {
            return Err("default_language must be enabled".into());
        }
        if !missing.is_empty() {
            return Err(format!("missing language packs: {}", missing.join(", ")).into());
        }
        let vad = read(&dir.join("silero_vad.onnx.gz"))?;
        let detector = if settings.auto_detect && languages.len() > 1 {
            let mut lid = lid::Model::from_bytes(&read(&dir.join("tinylid.bin.gz"))?)?;
            lid.set_vad(&vad)?;
            lid.set_threads(4);
            Some(lid)
        } else {
            None
        };
        Ok(Self {
            languages,
            default,
            detector,
            second_pass: settings.second_pass,
            vad,
            packs,
            files,
        })
    }

    pub fn language(&self, code: &str) -> Result<String> {
        let code = key(code);
        let base = code.split('-').next().unwrap();
        self.languages
            .iter()
            .find(|l| key(l) == code)
            .or_else(|| {
                self.languages
                    .iter()
                    .find(|l| key(l).split('-').next() == Some(base))
            })
            .cloned()
            .ok_or_else(|| format!("language {code} is not enabled").into())
    }

    pub fn model(&self, lang: &str) -> Result<&Models> {
        let file = self.files.get(lang).ok_or("unconfigured language")?;
        let pack = &self.packs[file];
        if pack.model.get().is_none() {
            let mut model = Models::load(Files {
                asr: &read(&pack.path)?,
                vad: &self.vad,
            })?;
            model.set_threads(4);
            let _ = pack.model.set(model);
        }
        Ok(pack.model.get().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_resolves_variants_and_shared_packs() {
        let catalog: Vec<Entry> =
            serde_json::from_str(include_str!("../tinyasr/models.json")).unwrap();
        assert_eq!(resolve("ZH_hant", &catalog).unwrap().0, "zh-Hant");
        assert_eq!(resolve("zh", &catalog).unwrap().0, "zh-Hans");
        assert_eq!(
            resolve("de", &catalog).unwrap().1,
            resolve("fr", &catalog).unwrap().1
        );
        assert!(resolve("tinylid", &catalog).is_err());
        assert!(resolve("xx", &catalog).is_err());
    }

    #[test]
    fn invalid_config_fails_before_loading_models() {
        for (settings, reason) in [
            ("languages=[]", "empty"),
            ("languages=['fr','FR']", "duplicate"),
            (
                "languages=['it']\ndefault_language='en'",
                "default_language",
            ),
            (
                "languages=['es','it','pt']",
                "missing language packs: en-es-it-pt.tzf.gz",
            ),
        ] {
            let err = EngineSet::load(Path::new("missing"), &format!("[tinyasr]\n{settings}"))
                .err()
                .unwrap();
            assert!(err.to_string().contains(reason), "{err}");
        }
    }

    #[test]
    fn one_pack_can_serve_multiple_languages_without_lid() {
        let models = EngineSet::load(
            Path::new("tinyasr/models"),
            "[tinyasr]\nlanguages=['fr','de']\nauto_detect=false\nsecond_pass=false",
        )
        .unwrap();
        assert!(models.detector.is_none());
        assert!(!models.second_pass);
        assert_eq!(models.default, "fr");
        assert_eq!(models.language("de-DE").unwrap(), "de");
        assert!(models.language("es").is_err());
        assert_eq!(models.packs.len(), 1);
        assert!(models.packs.values().all(|pack| pack.model.get().is_none()));
        assert!(std::ptr::eq(
            models.model("fr").unwrap(),
            models.model("de").unwrap()
        ));
    }
}
