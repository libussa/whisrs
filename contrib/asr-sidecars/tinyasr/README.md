# TinyASR for whisrs

This experimental local server handles one single-language dictation at a time.
It sends replaceable drafts while you speak. At stop it decodes the complete recording
again with beam width 4 and sends one final transcript. Both passes use TinyASR.
Streaming dictation skips whisrs LLM cleanup.

## Build and run

From this directory with Git and stable Rust, fetch the pinned source and four compressed
model files. For an existing sparse checkout at this revision, add the catalog
with `git -C tinyasr sparse-checkout add '/models.json'` before rebuilding.

```sh
git clone --filter=blob:none --no-checkout https://github.com/dkaraush/tinyasr tinyasr
git -C tinyasr sparse-checkout set --no-cone '/src/' '/include/' '/Cargo.*' '/models.json' \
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
language = "auto"

[openai-compatible-realtime]
url = "ws://127.0.0.1:17861/realtime"
profile = "lemonade"
model = "tinyasr"
turn_detection = "manual-commit"
```

Bind `whisrs toggle` to a KDE shortcut. For preview on Wayland, enable
[IBus or Fcitx 5 drafts](../../../docs/configuration.md#typing).
Without a draft input method, expect text at stop.

Use `whisrs toggle -l fr` to force French for one block. This requires a whisrs
build from this branch. Older clients can send `model = "auto"` or a fixed
language code but cannot forward the shortcut override.

## Configure the server

Without a config path, the server uses [the defaults](tinyasr.example.toml).
For more languages, save a separate file such as `languages.toml`:

```toml
[tinyasr]
languages = ["en", "fr", "es", "de", "it", "pt"]
default_language = "en"
auto_detect = true
second_pass = true
```

The example needs one extra pack. From this directory run

```sh
git -C tinyasr sparse-checkout add '/models/en-es-it-pt.tzf.gz'
./target/release/whisrs-tinyasr tinyasr/models languages.toml
```

Use the codes in [the pinned catalog](https://github.com/dkaraush/tinyasr/blob/82df8aaa266baacd80f54f80459028dd24e55b31/models.json).
The server reports missing filenames at startup. It never downloads files.
Each pack loads on first use and stays cached until exit. French and German
share one pack. Spanish, Italian and Portuguese also share one.

The first draft starts in the default language (the first entry if omitted)
or the last confidently detected language. TinyLID checks up to 30 seconds
of audio against the enabled languages. If the language changes, the server
replays buffered speech in that language. With uncertain audio it may keep the previous
language and return empty or incorrect text. If this happens, narrow the list or
use `whisrs toggle -l es` for Spanish. Choose one script per language or select a specific
enabled variant with the shortcut. Stop before switching languages.

Set `auto_detect = false` to use the default unless overridden. With one
language or detection disabled, TinyLID is unnecessary. Set `second_pass = false`
to finalize the streaming session without decoding the whole recording again.
Restart the server after changing the file.
