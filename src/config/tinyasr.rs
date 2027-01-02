//! TinyASR v10 language packs and helper files. Hashes cover compressed bytes.
use serde::{Deserialize, Serialize};
use std::path::Path;

const REVISION: &str = "688bb321efd4609a4ff1378647faba0a6ce4e48e";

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
    pub fn installed(&self, dir: &Path) -> bool {
        dir.join("tinyasr")
            .join(self.file)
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
        let mut files = vec![&VAD];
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
pub static LID: Pack = Pack {
    languages: &["tinylid"],
    file: "tinylid.bin.gz",
    sha256: "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876",
    size: 3877996,
};
pub static VAD: Pack = Pack {
    languages: &["silero-vad"],
    file: "silero_vad.onnx.gz",
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    size: 1936861,
};
pub static PACKS: &[Pack] = &[
    Pack {
        languages: &["en", "ru", "uk"],
        file: "en-ru-uk.tzf.gz",
        sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
        size: 33400935,
    },
    Pack {
        languages: &["es", "it", "pt"],
        file: "en-es-it-pt.tzf.gz",
        sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
        size: 32201841,
    },
    Pack {
        languages: &["fr", "de"],
        file: "fr-de.tzf.gz",
        sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
        size: 32274593,
    },
    Pack {
        languages: &["pl", "cs", "sk"],
        file: "pl-cs-sk.tzf.gz",
        sha256: "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd",
        size: 31813763,
    },
    Pack {
        languages: &["nl", "sv", "no-Bokmål", "no-Nynorsk", "da", "is", "af"],
        file: "nl-sv-no-da-is-af.tzf.gz",
        sha256: "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234",
        size: 38278216,
    },
    Pack {
        languages: &["ro", "sq"],
        file: "ro-sq.tzf.gz",
        sha256: "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91",
        size: 36809390,
    },
    Pack {
        languages: &["hu", "fi", "et"],
        file: "hu-fi-et.tzf.gz",
        sha256: "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353",
        size: 37774766,
    },
    Pack {
        languages: &["el"],
        file: "el.tzf.gz",
        sha256: "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361",
        size: 35845004,
    },
    Pack {
        languages: &["bg", "sr", "sr-Latn", "hr", "bs", "sl", "mk"],
        file: "bg-sr-hr-bs-sl-mk.tzf.gz",
        sha256: "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189",
        size: 36792910,
    },
    Pack {
        languages: &["be"],
        file: "be.tzf.gz",
        sha256: "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744",
        size: 36771925,
    },
    Pack {
        languages: &["lt", "lv"],
        file: "lt-lv.tzf.gz",
        sha256: "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991",
        size: 36807639,
    },
    Pack {
        languages: &["hi", "hi-Deva", "mr", "mr-Deva", "ur"],
        file: "hi-mr-ur.tzf.gz",
        sha256: "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed",
        size: 31845582,
    },
    Pack {
        languages: &["bn"],
        file: "bn.tzf.gz",
        sha256: "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791",
        size: 35834382,
    },
    Pack {
        languages: &["gu", "pa", "si", "or", "as"],
        file: "gu-bn-pa-si-or-as.tzf.gz",
        sha256: "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d",
        size: 38290793,
    },
    Pack {
        languages: &["ta", "te", "kn", "ml"],
        file: "ta-te-kn-ml.tzf.gz",
        sha256: "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853",
        size: 38749394,
    },
    Pack {
        languages: &["zh-Hans", "zh-Hant"],
        file: "zh.tzf.gz",
        sha256: "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
        size: 37248428,
    },
    Pack {
        languages: &["ja", "ja-Hira", "ja-Kana"],
        file: "ja.tzf.gz",
        sha256: "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7",
        size: 38764152,
    },
    Pack {
        languages: &["yue"],
        file: "yue.tzf.gz",
        sha256: "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e",
        size: 39728127,
    },
    Pack {
        languages: &["ko"],
        file: "ko.tzf.gz",
        sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
        size: 37771646,
    },
    Pack {
        languages: &[
            "ar",
            "ar-EG",
            "ar-Levantine",
            "ar-Gulf",
            "ar-IQ",
            "ar-MA",
            "ar-DZ",
            "ar-TN",
            "ar-LY",
            "ar-SD",
            "ar-YE",
            "ar-MR",
        ],
        file: "ar.tzf.gz",
        sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
        size: 31288180,
    },
    Pack {
        languages: &["fa"],
        file: "fa.tzf.gz",
        sha256: "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f",
        size: 35815690,
    },
    Pack {
        languages: &["am"],
        file: "am.tzf.gz",
        sha256: "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827",
        size: 36730123,
    },
    Pack {
        languages: &["ku-Kurmanji", "ku-Sorani"],
        file: "ku.tzf.gz",
        sha256: "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8",
        size: 36787158,
    },
    Pack {
        languages: &["he"],
        file: "he.tzf.gz",
        sha256: "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365",
        size: 37799563,
    },
    Pack {
        languages: &["id", "ms"],
        file: "id-ms.tzf.gz",
        sha256: "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac",
        size: 31307736,
    },
    Pack {
        languages: &["vi"],
        file: "vi.tzf.gz",
        sha256: "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe",
        size: 36794068,
    },
    Pack {
        languages: &["th", "lo"],
        file: "th-lo.tzf.gz",
        sha256: "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8",
        size: 36804870,
    },
    Pack {
        languages: &["my"],
        file: "my.tzf.gz",
        sha256: "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce",
        size: 35838550,
    },
    Pack {
        languages: &["km"],
        file: "en-km.tzf.gz",
        sha256: "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590",
        size: 30127841,
    },
    Pack {
        languages: &["tr", "az"],
        file: "tr-az.tzf.gz",
        sha256: "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78",
        size: 31313496,
    },
    Pack {
        languages: &["uz-Latn", "uz-Latin-Russian", "uz-Cyrl"],
        file: "uz.tzf.gz",
        sha256: "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546",
        size: 34192838,
    },
    Pack {
        languages: &["kk", "ky"],
        file: "kk-ky.tzf.gz",
        sha256: "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12",
        size: 37766858,
    },
    Pack {
        languages: &["tg"],
        file: "tg.tzf.gz",
        sha256: "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69",
        size: 36742394,
    },
    Pack {
        languages: &["tk"],
        file: "tk.tzf.gz",
        sha256: "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967",
        size: 36778359,
    },
    Pack {
        languages: &["mn"],
        file: "mn.tzf.gz",
        sha256: "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295",
        size: 36715471,
    },
    Pack {
        languages: &["tt", "ba"],
        file: "tt-ba.tzf.gz",
        sha256: "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052",
        size: 37754681,
    },
    Pack {
        languages: &["ka", "hy"],
        file: "ka-hy.tzf.gz",
        sha256: "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b",
        size: 36813389,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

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
            [VAD.file, LID.file, "fr-de.tzf.gz", "en-es-it-pt.tzf.gz"]
        );
        settings.auto_detect = false;
        assert_eq!(
            files(&settings),
            [VAD.file, "fr-de.tzf.gz", "en-es-it-pt.tzf.gz"]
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
        for pack in PACKS.iter().chain([&VAD, &LID]) {
            assert_eq!(pack.sha256.len(), 64);
            assert!(pack.sha256.bytes().all(|c| c.is_ascii_hexdigit()));
            assert!(pack.url().contains(REVISION));
        }
        assert_eq!(resolve("ZH_hant").unwrap().0, "zh-Hant");
        assert_eq!(resolve("zh").unwrap().0, "zh-Hans");
        for langs in [vec![], vec!["fr", "FR"], vec!["tinylid"], vec!["xx"]] {
            let cfg = LocalTinyAsrConfig {
                languages: langs.into_iter().map(String::from).collect(),
                ..Default::default()
            };
            assert!(cfg.required().is_err());
        }
    }
}
