//! One connection per dictation. Only the full recording decode may type text.
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::{
    error::Error,
    fs::File,
    io::Read,
    net::{TcpListener, TcpStream},
    path::Path,
    time::Duration,
};
use tinyasr::{Event, Files, Models, Session, Transcription, Word, lid};
use tungstenite::{
    Message, WebSocket,
    handshake::server::{ErrorResponse, Request, Response},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const RATE: usize = 16000;
struct EngineSet {
    en: Models,
    fr: Models,
    detector: lid::Model,
}

impl EngineSet {
    fn load(dir: &Path) -> Result<Self> {
        let read = |name: &str| -> Result<Vec<u8>> {
            let mut data = Vec::new();
            GzDecoder::new(File::open(dir.join(name))?).read_to_end(&mut data)?;
            Ok(data)
        };
        let vad = read("silero_vad.onnx.gz")?;
        let load = |name| -> Result<Models> {
            let mut model = Models::load(Files {
                asr: &read(name)?,
                vad: &vad,
            })?;
            model.set_threads(4);
            Ok(model)
        };
        let mut detector = lid::Model::from_bytes(&read("tinylid.bin.gz")?)?;
        detector.set_vad(&vad)?;
        detector.set_threads(4);
        Ok(Self {
            en: load("en-ru-uk.tzf.gz")?,
            fr: load("fr-de.tzf.gz")?,
            detector,
        })
    }
    fn model(&self, lang: &str) -> &Models {
        if lang == "fr" { &self.fr } else { &self.en }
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

fn frame(data: &str) -> Result<Vec<f32>> {
    let bytes = STANDARD.decode(data)?;
    if bytes.len() % 2 != 0 {
        return Err("unaligned PCM".into());
    }
    Ok(bytes
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.)
        .collect())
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

fn dictate(ws: &mut WebSocket<TcpStream>, models: &EngineSet, last: &mut String) -> Result<()> {
    let update: Value = serde_json::from_str(ws.read()?.to_text()?)?;
    if update["type"] != "session.update" || !update["session"]["turn_detection"].is_null() {
        return Err("use lemonade with manual-commit".into());
    }
    let mode = update["session"]["model"].as_str().unwrap_or_default();
    let mut lang = match mode {
        "en" | "fr" => mode.to_owned(),
        "auto" | "tinyasr" => last.clone(),
        _ => return Err("expected model auto, en or fr".into()),
    };
    let mut detecting = mode != "en" && mode != "fr";
    let mut detection = Detection::default();
    let mut check_at = 2 * RATE;
    let mut live = Session::new(models.model(&lang), &lang, Default::default())?;
    let mut audio = Vec::new();
    let mut draft = Draft::default();
    let mut previous = String::new();
    ws.send(Message::text(json!({"type":"session.updated"}).to_string()))?;
    loop {
        let msg = match ws.read()? {
            Message::Text(s) => s,
            Message::Close(_) => return Ok(()),
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => return Err("expected JSON".into()),
        };
        let data: Value = serde_json::from_str(&msg)?;
        let stopping = match data["type"].as_str() {
            Some("input_audio_buffer.commit") => true,
            Some("input_audio_buffer.append") => false,
            _ => return Err("unsupported event".into()),
        };
        let mut start = audio.len();
        if !stopping {
            audio.extend(frame(data["audio"].as_str().ok_or("missing audio")?)?);
            if audio.len() > RATE * 300 {
                return Err("five minute dictation limit".into());
            }
        }
        if detecting && !audio.is_empty() && (stopping || audio.len() >= check_at) {
            check_at = if audio.len() >= 30 * RATE {
                usize::MAX
            } else {
                audio.len() + 2 * RATE
            };
            if let Some((candidate, p)) = models
                .detector
                .detect(&audio[..audio.len().min(30 * RATE)], &["en", "fr"])
            {
                if detection.choose(&candidate, p, audio.len().min(30 * RATE), stopping) {
                    detecting = false;
                    if p >= 0.85 {
                        last.clone_from(&candidate)
                    }
                    if candidate != lang {
                        lang = candidate;
                        if !stopping {
                            live = Session::new(models.model(&lang), &lang, Default::default())?;
                            draft = Draft::default();
                            start = 0;
                        }
                    }
                }
            }
        }
        if stopping {
            let mut pass = Transcription::new(models.model(&lang), &lang, 4)?;
            pass.push(&audio);
            pass.finish();
            let mut text = String::new();
            append(&mut text, pass.flatten());
            ws.send(Message::text(json!({"type":"conversation.item.input_audio_transcription.completed","item_id":"block","transcript":text}).to_string()))?;
            return Ok(());
        }
        let events = live.push(&audio[start..]);
        if !events.is_empty() {
            let text = draft.update(events);
            if text != previous {
                ws.send(Message::text(json!({"type":"conversation.item.input_audio_transcription.delta","item_id":"block","delta":text}).to_string()))?;
                previous = text;
            }
        }
    }
}

fn serve(stream: TcpStream, models: &EngineSet, last: &mut String) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut ws = tungstenite::accept_hdr(stream, |req: &Request, res: Response| {
        if req.headers().contains_key("origin") {
            let mut rejection = ErrorResponse::new(None);
            *rejection.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            return Err(rejection);
        }
        Ok(res)
    })?;
    if let Err(e) = dictate(&mut ws, models, last) {
        let _ = ws.send(Message::text(
            json!({"type":"error","error":{"message":e.to_string()}}).to_string(),
        ));
        return Err(e);
    }
    let _ = ws.close(None);
    Ok(())
}

fn main() -> Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("provide the models directory")?;
    let models = EngineSet::load(Path::new(&dir))?;
    let mut last = "en".to_string();
    let listener = TcpListener::bind("127.0.0.1:17861")?;
    eprintln!("TinyASR ready on ws://127.0.0.1:17861/realtime");
    for stream in listener.incoming() {
        if let Err(e) = serve(stream?, &models, &mut last) {
            eprintln!("dictation failed: {e}")
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn decode_signed_mono() {
        assert_eq!(
            frame(&STANDARD.encode([0, 128, 0, 64])).unwrap(),
            vec![-1., 0.5]
        );
        assert!(frame("AA==").is_err());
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
    }
}
