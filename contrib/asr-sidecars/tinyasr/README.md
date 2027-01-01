# TinyASR for whisrs

This experimental local server handles one English or French dictation at a time.
It sends replaceable drafts while you speak. At stop it decodes the complete recording
again with beam width 4 and sends one final transcript. Both passes use TinyASR.
Streaming dictation skips whisrs LLM cleanup.

## Build and run

From this directory with Git and stable Rust, fetch the pinned source and four compressed
model files. Skip the Git steps if this checkout already contains that version.

```sh
git clone --filter=blob:none --no-checkout https://github.com/dkaraush/tinyasr tinyasr
git -C tinyasr sparse-checkout set --no-cone '/src/' '/include/' '/Cargo.*' \
    '/models/en-ru-uk.tzf.gz' '/models/fr-de.tzf.gz' \
    '/models/silero_vad.onnx.gz' '/models/tinylid.bin.gz'
git -C tinyasr checkout --detach 82df8aaa266baacd80f54f80459028dd24e55b31
cargo test --locked --release
cargo build --locked --release
./target/release/whisrs-tinyasr tinyasr/models
```

Leave it running. The server listens on IPv4 loopback and accepts local clients
without authentication. It keeps up to five minutes of audio in memory per session.
Start with short blocks since whisrs waits up to 30 seconds for the final result.

## Configure whisrs

Merge these settings into your existing config.toml and run `whisrs restart`.

```toml
[general]
backend = "openai-compatible-realtime"

[openai-compatible-realtime]
url = "ws://127.0.0.1:17861/realtime"
profile = "lemonade"
model = "auto"
turn_detection = "manual-commit"
```

Bind `whisrs toggle` to a KDE shortcut. For preview on Wayland, enable
[IBus or Fcitx 5 drafts](../../../docs/configuration.md#typing).
Without a draft input method, expect text at stop.

Use `model = "en"` or `"fr"` to force a language. The Lemonade protocol omits
the language override from `whisrs toggle -l`. In auto mode the first draft starts
in English or the last confidently detected language. TinyLID checks the first
30 seconds and can replay buffered audio in the other language. A short phrase
may stay in the previous language. Stop before switching languages.
