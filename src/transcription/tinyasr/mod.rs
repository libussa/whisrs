//! Offline dictation. Each session runs on a blocking worker so inference
//! never stalls the async runtime. Only final text reaches ordinary typing.
mod models;
use super::{
    DraftStream, StreamEvent, StreamText, Transcript, TranscriptionBackend, TranscriptionConfig,
};
use crate::{audio::AudioChunk, config::tinyasr::LocalTinyAsrConfig};
use anyhow::{Context, Result};
use async_trait::async_trait;
use models::EngineSet;
use std::sync::{Arc, Mutex};
use tinyasr::{Event, Session, Transcription, Word};
use tokio::sync::mpsc;

const RATE: usize = crate::audio::capture::SAMPLE_RATE as usize;
const MAX_SAMPLES: usize = RATE * 60 * 5;

pub struct Backend {
    settings: LocalTinyAsrConfig,
    cache: Arc<Mutex<Option<State>>>,
}
struct State {
    models: EngineSet,
    last: String,
}
impl Backend {
    pub fn new(settings: LocalTinyAsrConfig) -> Self {
        Self {
            settings,
            cache: Default::default(),
        }
    }
    async fn run(
        &self,
        mut rx: mpsc::Receiver<AudioChunk>,
        events: Option<mpsc::Sender<StreamEvent>>,
        config: &TranscriptionConfig,
    ) -> Result<String> {
        let settings = self.settings.clone();
        let config = config.clone();
        let cache = self.cache.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("TinyASR worker failed"))?;
            if guard.is_none() {
                let models = EngineSet::load(crate::config::setup::default_model_dir(), settings)?;
                let last = models
                    .settings
                    .language(&models.settings.languages[0])
                    .map_err(anyhow::Error::msg)?;
                *guard = Some(State { models, last });
            }
            let State { models, last } = guard.as_mut().unwrap();
            dictate(&mut rx, events.as_ref(), models, last, &config)
        })
        .await?
    }
}
#[async_trait]
impl DraftStream for Backend {
    async fn transcribe_drafts(
        &self,
        rx: mpsc::Receiver<AudioChunk>,
        events: mpsc::Sender<StreamEvent>,
        config: &TranscriptionConfig,
    ) -> Result<()> {
        let text = self.run(rx, Some(events.clone()), config).await?;
        let _ = events.send(StreamEvent::Final(text)).await;
        Ok(())
    }
}
#[async_trait]
impl TranscriptionBackend for Backend {
    async fn transcribe(&self, audio: &[u8], config: &TranscriptionConfig) -> Result<String> {
        // A recovery file is deleted on success. Never silently truncate it.
        let samples = super::decode_wav_samples(audio)?;
        anyhow::ensure!(
            samples.len() <= MAX_SAMPLES,
            "TinyASR audio exceeds five minutes"
        );
        let (tx, rx) = mpsc::channel(1);
        tx.send(samples).await?;
        drop(tx);
        self.run(rx, None, config).await
    }
    async fn transcribe_stream(
        &self,
        rx: mpsc::Receiver<AudioChunk>,
        tx: mpsc::Sender<String>,
        config: &TranscriptionConfig,
    ) -> Result<()> {
        let text = self.run(rx, None, config).await?;
        if !text.is_empty() {
            let _ = tx.send(text).await;
        }
        Ok(())
    }
    fn supports_streaming(&self) -> bool {
        true
    }
    fn max_dictation_samples(&self) -> Option<usize> {
        Some(MAX_SAMPLES)
    }
    fn draft_stream(&self) -> Option<&dyn DraftStream> {
        Some(self)
    }
    fn sends_prompt(&self, _: &TranscriptionConfig) -> bool {
        true
    }
    fn stream_text(&self) -> StreamText {
        StreamText::Phrases
    }
    async fn transcribe_segments(&self, _: &[u8], _: &TranscriptionConfig) -> Result<Transcript> {
        Err(super::live_only_error("local-tinyasr"))
    }
    fn max_segment_chunk_secs(&self, _: &TranscriptionConfig) -> Option<u32> {
        None
    }
}
fn append(text: &mut String, words: impl IntoIterator<Item = Word>) {
    for w in words {
        if !w.join && !text.is_empty() {
            text.push(' ')
        }
        text.push_str(&w.text)
    }
}

#[derive(Default)]
struct Draft {
    committed: String,
    partial: String,
}
impl Draft {
    // TinyLID can switch languages at stop without restarting the live session.
    // Only finalize it when the whole second pass is blank and the languages agree.
    fn after_second_pass(
        mut self,
        text: String,
        same_language: bool,
        finish_live: impl FnOnce() -> Vec<Event>,
    ) -> String {
        if same_language && text.trim().is_empty() {
            self.update(finish_live());
            // Never insert a provisional draft, even if finish emitted no words.
            self.committed
        } else {
            text
        }
    }

    fn update(&mut self, events: Vec<Event>) -> String {
        for event in events {
            match event {
                Event::Commit(words) => {
                    append(&mut self.committed, words);
                    self.partial.clear()
                }
                Event::Partial { open, tail } => {
                    self.partial.clear();
                    append(&mut self.partial, open.into_iter().chain(tail))
                }
                Event::Replace(words) => {
                    self.committed.clear();
                    self.partial.clear();
                    append(&mut self.committed, words)
                }
                Event::Eou { .. } => {}
            }
        }
        format!("{} {}", self.committed, self.partial)
            .trim()
            .to_owned()
    }
}

// A weak guess can select this block only after two checks at
// least two seconds apart. Only a confident choice changes the next default.
#[derive(Default)]
struct Detection {
    previous: Option<String>,
    checked: usize,
}

impl Detection {
    fn choose(&mut self, lang: &str, confidence: f32, samples: usize, stopping: bool) -> bool {
        let repeated = self.previous.as_deref() == Some(lang) && samples >= self.checked + 2 * RATE;
        self.previous = Some(lang.to_owned());
        self.checked = samples;
        confidence >= 0.85 || repeated || (stopping && confidence >= 0.4)
    }
}

// TinyASR 0.2.0 builds one context graph per decoder. Setting raw context
// after explicit phrases would erase them. With both, give the vocabulary
// first claim on the 64 input slots and fill the rest from the prompt.
#[derive(Debug, PartialEq)]
enum Bias<'a> {
    Automatic(Option<&'a str>),
    Phrases(Vec<&'a str>),
}

impl<'a> Bias<'a> {
    fn new(keyterms: &'a [String], prompt: Option<&'a str>) -> Self {
        const LIMIT: usize = 64;
        let mut phrases = Vec::new();
        for term in keyterms.iter().map(|s| s.trim()) {
            if !term.is_empty() && !phrases.contains(&term) {
                phrases.push(term);
                if phrases.len() == LIMIT {
                    break;
                }
            }
        }
        if phrases.is_empty() {
            return Self::Automatic(prompt);
        }
        if let Some(text) = prompt {
            for word in text.split_whitespace() {
                if phrases.len() == LIMIT {
                    break;
                }
                let word = word.trim_matches(|c: char| !c.is_alphanumeric());
                if (3..=32).contains(&word.chars().count()) && !phrases.contains(&word) {
                    phrases.push(word);
                }
            }
        }
        Self::Phrases(phrases)
    }
}

fn dictate(
    rx: &mut mpsc::Receiver<AudioChunk>,
    events: Option<&mpsc::Sender<StreamEvent>>,
    models: &EngineSet,
    last: &mut String,
    config: &TranscriptionConfig,
) -> Result<String> {
    let bias = Bias::new(&config.keyterms, config.prompt.as_deref());
    let mode = config.language.as_str();
    let automatic = mode == "auto" || mode.is_empty();
    let mut lang = if automatic {
        last.clone()
    } else {
        models.settings.language(mode).map_err(anyhow::Error::msg)?
    };
    let mut detecting = automatic && models.detector.is_some();
    let candidates = models
        .settings
        .languages
        .iter()
        .map(|code| crate::config::tinyasr::resolve(code).map(|(lang, _)| lang))
        .collect::<Result<Vec<_>, _>>()
        .map_err(anyhow::Error::msg)?;
    let mut detection = Detection::default();
    let mut check_at = 2 * RATE;
    let session = |code: &str| -> Result<Session<'_>> {
        let mut live = Session::new(models.model(code)?, code, Default::default())
            .map_err(anyhow::Error::msg)?;
        match &bias {
            Bias::Automatic(Some(text)) => live.set_context(&[(text, 1.0)], 0.0),
            Bias::Automatic(None) => {}
            Bias::Phrases(terms) => live.set_context_phrases(terms, 0.0),
        }
        Ok(live)
    };
    let mut live = session(&lang)?;
    let mut audio = Vec::new();
    let mut draft = Draft::default();
    let mut previous = String::new();
    loop {
        // Also bound callers outside the daemon. Reaching the cap is EOF,
        // including when it lands in the middle of the last chunk.
        let remaining = MAX_SAMPLES - audio.len();
        let chunk = if remaining == 0 {
            None
        } else {
            rx.blocking_recv()
        };
        let stopping = chunk.is_none();
        let mut start = audio.len();
        if let Some(samples) = chunk {
            audio.extend(
                samples
                    .into_iter()
                    .take(remaining)
                    .map(|sample| sample as f32 / 32768.),
            );
        }
        if stopping && audio.is_empty() {
            return Ok(String::new());
        }
        if detecting && !audio.is_empty() && (stopping || audio.len() >= check_at) {
            check_at = if audio.len() >= 30 * RATE {
                usize::MAX
            } else {
                audio.len() + 2 * RATE
            };
            if let Some((candidate, p)) = models
                .detector
                .as_ref()
                .and_then(|detector| {
                    detector.detect(&audio[..audio.len().min(30 * RATE)], &candidates)
                })
                .and_then(|(code, p)| models.settings.language(&code).ok().map(|lang| (lang, p)))
                .filter(|(candidate, p)| {
                    detection.choose(candidate, *p, audio.len().min(30 * RATE), stopping)
                })
            {
                detecting = false;
                if p >= 0.85 {
                    last.clone_from(&candidate)
                }
                if candidate != lang {
                    lang = candidate;
                    if !stopping || !models.settings.second_pass {
                        live = session(&lang)?;
                        draft = Draft::default();
                        start = 0;
                    }
                }
            }
        }
        if stopping {
            let text = if models.settings.second_pass {
                let mut pass = Transcription::new(models.model(&lang)?, &lang, 4)
                    .map_err(anyhow::Error::msg)?;
                match &bias {
                    Bias::Automatic(Some(text)) => pass.set_context(&[(text, 1.0)], 0.0),
                    Bias::Automatic(None) => {}
                    Bias::Phrases(terms) => pass.set_context_phrases(terms, 0.0),
                }
                pass.push(&audio);
                pass.finish();
                let mut text = String::new();
                let same_language = live.lang() == pass.lang();
                append(&mut text, pass.flatten());
                draft.after_second_pass(text, same_language, || live.finish())
            } else {
                if start < audio.len() {
                    draft.update(live.push(&audio[start..]));
                }
                draft.update(live.finish())
            };
            return Ok(text);
        }
        let updates = live.push(&audio[start..]);
        if !updates.is_empty() {
            let text = draft.update(updates);
            if let Some(tx) = events {
                if text != previous {
                    tx.blocking_send(StreamEvent::Draft(text.clone()))
                        .context("draft receiver closed")?;
                    previous = text;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_phrases_keep_acronyms_and_names_together() {
        let terms = [" AI ".into(), " ".into(), "Claude Code".into(), "AI".into()];
        assert_eq!(
            Bias::new(&terms, Some("GPU, AI & NixOS.")),
            Bias::Phrases(vec!["AI", "Claude Code", "GPU", "NixOS"])
        );
        let prompt = Some("Talking about Kubernetes");
        assert_eq!(Bias::new(&[" ".into()], prompt), Bias::Automatic(prompt));
        assert_eq!(Bias::new(&[], None), Bias::Automatic(None));

        let terms: Vec<_> = (0..65).map(|i| format!("name{i}")).collect();
        let Bias::Phrases(phrases) = Bias::new(&terms, prompt) else {
            panic!("expected explicit phrases");
        };
        assert_eq!(phrases, terms[..64]);
    }

    #[test]
    fn short_uncertain_guess_keeps_default() {
        let mut d = Detection::default();
        assert!(!d.choose("fr", 0.24, 2 * RATE, false));
        assert!(!d.choose("fr", 0.24, 2 * RATE, true));
        assert!(d.choose("fr", 0.21, 4 * RATE, false));
    }
    #[test]
    fn disagreement_needs_more_audio() {
        let mut d = Detection::default();
        assert!(!d.choose("fr", 0.3, 2 * RATE, false));
        assert!(!d.choose("en", 0.3, 4 * RATE, false));
        assert!(d.choose("fr", 0.91, 6 * RATE, false));
    }
    #[test]
    fn only_a_blank_second_pass_in_the_live_language_uses_finalized_words() {
        for (text, same_language, expected) in [
            ("Second pass", true, "Second pass"),
            ("Bonjour", false, "Bonjour"),
            ("", false, ""),
            ("", true, "Live final"),
            (" \n", true, "Live final"),
        ] {
            let draft = Draft {
                committed: "Live".into(),
                partial: "provisional".into(),
            };
            let result = draft.after_second_pass(text.into(), same_language, || {
                assert!(same_language && text.trim().is_empty());
                vec![Event::Commit(vec![Word {
                    text: "final".into(),
                    start: 0.,
                    end: 0.,
                    join: false,
                }])]
            });
            assert_eq!(result, expected);
        }
        let draft = Draft {
            partial: "unconfirmed".into(),
            ..Default::default()
        };
        assert_eq!(draft.after_second_pass(String::new(), true, Vec::new), "");
    }

    #[test]
    fn draft_replaces_instead_of_appending() {
        let word = |s: &str| Word {
            text: s.into(),
            start: 0.,
            end: 0.,
            join: false,
        };
        let mut draft = Draft::default();
        let partial = |s: &str| Event::Partial {
            open: vec![],
            tail: vec![word(s)],
        };
        assert_eq!(draft.update(vec![partial("Hi")]), "Hi");
        assert_eq!(
            draft.update(vec![Event::Commit(vec![word("Hello")]), partial("world")]),
            "Hello world"
        );
        assert_eq!(draft.update(vec![partial("there")]), "Hello there");
        // TinyPar replaces all live text at finish, joining both sides of a break.
        let formatted = vec![
            word("Hello."),
            Word {
                join: true,
                ..word("\n\n")
            },
            Word {
                join: true,
                ..word("Next")
            },
            word("paragraph."),
        ];
        assert_eq!(
            draft.update(vec![Event::Replace(formatted)]),
            "Hello.\n\nNext paragraph."
        );
    }
}
