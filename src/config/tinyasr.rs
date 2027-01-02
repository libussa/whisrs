//! TinyASR language packs and helper files. Hashes cover compressed bytes.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod catalog;
use catalog::REVISION;
pub use catalog::{LID, PACKS, PAR, VAD};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pack {
    pub languages: &'static [&'static str],
    pub file: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

impl Pack {
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{REVISION}/models/{}",
            self.file
        )
    }

    // Setup verifies the compressed bytes before installing them here.
    // Revisions can share unchanged packs, even when other packs change.
    pub fn directory(&self, models: &Path) -> PathBuf {
        models.join("tinyasr").join(self.sha256)
    }

    pub fn path(&self, models: &Path) -> PathBuf {
        self.directory(models).join(self.file)
    }

    pub fn installed(&self, models: &Path) -> bool {
        self.path(models)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == self.size)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LocalTinyAsrConfig {
    pub languages: Vec<String>,
    pub auto_detect: bool,
    pub second_pass: bool,
}
impl Default for LocalTinyAsrConfig {
    fn default() -> Self {
        Self {
            languages: vec!["en".into(), "fr".into()],
            auto_detect: true,
            second_pass: true,
        }
    }
}

pub fn key(code: &str) -> String {
    let code = code.trim().to_lowercase().replace('_', "-");
    match code.as_str() {
        "no-bokmal" => "no-bokmål".into(),
        "ar-levant" => "ar-levantine".into(),
        _ => code,
    }
}

pub fn resolve(code: &str) -> Result<(&'static str, &'static Pack), String> {
    let code = key(code);
    let mut fallback = None;
    for pack in PACKS {
        for &lang in pack.languages {
            let name = key(lang);
            if name == code {
                return Ok((lang, pack));
            }
            if name.split('-').next() == Some(code.as_str()) && fallback.is_none() {
                fallback = Some((lang, pack))
            }
        }
    }
    fallback.ok_or_else(|| format!("unsupported TinyASR language: {code}"))
}
impl LocalTinyAsrConfig {
    pub fn required(&self) -> Result<Vec<&'static Pack>, String> {
        if self.languages.is_empty() {
            return Err("select at least one TinyASR language".into());
        }
        let mut files = vec![&VAD, &PAR];
        if self.auto_detect && self.languages.len() > 1 {
            files.push(&LID)
        }
        let mut seen = Vec::new();
        for code in &self.languages {
            let (lang, pack) = resolve(code)?;
            if seen.contains(&lang) {
                return Err(format!("duplicate TinyASR language: {code}"));
            }
            seen.push(lang);
            if !files.contains(&pack) {
                files.push(pack)
            }
        }
        Ok(files)
    }
    pub fn language(&self, code: &str) -> Result<String, String> {
        let code = key(code);
        let base = code.split('-').next().unwrap();
        let mut fallback = None;
        for name in &self.languages {
            let (lang, _) = resolve(name)?;
            if key(lang) == code {
                return Ok(lang.into());
            }
            if key(lang).split('-').next() == Some(base) && fallback.is_none() {
                fallback = Some(lang.to_owned())
            }
        }
        fallback
            .ok_or_else(|| format!("language {code} is not enabled in [local-tinyasr] languages"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_size_replacement_needs_a_new_download() {
        let models = tempfile::tempdir().unwrap();
        let models = models.path();
        let old = Pack { size: 3, ..VAD };
        let new = Pack {
            sha256: LID.sha256,
            ..old
        };
        std::fs::create_dir_all(old.directory(models)).unwrap();
        std::fs::write(old.path(models), b"old").unwrap();
        assert!(old.installed(models));
        assert!(!new.installed(models));

        std::fs::create_dir_all(new.directory(models)).unwrap();
        std::fs::write(new.path(models), b"new").unwrap();
        assert!(new.installed(models));
        assert_eq!(std::fs::read(old.path(models)).unwrap(), b"old");
    }

    #[test]
    fn shared_packs_and_helpers_are_downloaded_once() {
        let mut settings = LocalTinyAsrConfig {
            languages: ["de", "fr", "es", "pt", "it"].map(String::from).to_vec(),
            ..Default::default()
        };
        let files = |s: &LocalTinyAsrConfig| {
            s.required()
                .unwrap()
                .into_iter()
                .map(|f| f.file)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            files(&settings),
            [
                VAD.file,
                PAR.file,
                LID.file,
                "fr-de.tzf.gz",
                "en-es-it-pt.tzf.gz"
            ]
        );
        settings.auto_detect = false;
        assert_eq!(
            files(&settings),
            [VAD.file, PAR.file, "fr-de.tzf.gz", "en-es-it-pt.tzf.gz"]
        );
        assert_eq!(settings.language("de-DE").unwrap(), "de");
        assert!(settings.language("en").is_err());
    }

    #[test]
    fn validates_catalog_and_settings() {
        let all = LocalTinyAsrConfig {
            languages: PACKS
                .iter()
                .flat_map(|p| p.languages)
                .map(|&s| s.into())
                .collect(),
            ..Default::default()
        };
        for lang in &all.languages {
            let tag = crate::validate_language_override(lang).unwrap();
            assert_eq!(all.language(&tag).unwrap(), *lang);
        }
        for (alias, expected) in [("no-Bokmal", "no-Bokmål"), ("ar-Levant", "ar-Levantine")] {
            let tag = crate::validate_language_override(alias).unwrap();
            assert_eq!(all.language(&tag).unwrap(), expected);
        }
        for pack in PACKS.iter().chain([&VAD, &LID, &PAR]) {
            assert_eq!(pack.sha256.len(), 64);
            assert!(pack.sha256.bytes().all(|c| c.is_ascii_hexdigit()));
            assert!(pack.url().contains(REVISION));
        }
        assert_eq!(resolve("ZH_hant").unwrap().0, "zh-Hant");
        assert_eq!(resolve("zh").unwrap().0, "zh-Hans");
        for langs in [
            vec![],
            vec!["fr", "FR"],
            vec!["tinylid"],
            vec!["tinypar"],
            vec!["xx"],
        ] {
            let cfg = LocalTinyAsrConfig {
                languages: langs.into_iter().map(String::from).collect(),
                ..Default::default()
            };
            assert!(cfg.required().is_err());
        }
    }
}
