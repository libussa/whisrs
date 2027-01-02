# Offline dictation with TinyASR

1. Run `whisrs setup`, choose `local-tinyasr` and select the languages you use.
2. Select `auto` on the language step. Press Enter to download missing packs.
3. Finish setup and run `whisrs restart`. Bind `whisrs toggle` to a desktop shortcut.
   On KDE Plasma, add a command in System Settings → Keyboard → Shortcuts.
4. To see the draft while speaking, set up [IBus or Fcitx 5](configuration.md#typing).
   With ordinary typing, the text appears once at stop.

The daemon runs TinyASR directly on the CPU. If you previously used the experimental
WebSocket server, stop it and select the new backend. You can remove the old
`[openai-compatible-realtime]` settings if no other profile needs them.

## Configuration

For example, to detect English, French, German and Spanish, merge these settings
into `config.toml` or change the values in `whisrs config`.

```toml
[general]
backend = "local-tinyasr"
language = "auto"

[local-tinyasr]
languages = ["en", "fr", "de", "es"]
auto_detect = true
second_pass = true
```

The default list is English and French. Run setup again when you add a language
that needs another pack. French and German share a pack. Use one language per
dictation. To force a particular enabled language for one block, use
`whisrs toggle -l fr`. A fixed `[general] language` takes precedence over detection.
The shortcuts `-l no-Bokmal` and `-l ar-Levant` also select `no-Bokmål` and
`ar-Levantine`, respectively.

The first language is the initial fallback. With detection enabled, TinyLID checks
the first 30 seconds for an enabled language. A confident detection becomes the
next fallback until the backend restarts. On short or unclear speech, detection
can pick the wrong language and produce missing or incorrect text. Narrow the
list or use the shortcut override if that happens. With detection off and
`language = "auto"`, the first language is used.

The default second pass decodes the whole block again before inserting it.
Set `second_pass = false` to finalize the live session instead. Both modes
automatically stop recording at five minutes and deliver the transcript,
even with silence detection off. Start a new dictation to continue.
Streaming skips LLM cleanup.
Use a separate recording backend for meeting tracks.

## Model files

Setup downloads pinned files from Hugging Face into
`$XDG_DATA_HOME/whisrs/models/tinyasr/` (usually
`~/.local/share/whisrs/models/tinyasr/`). Each download is checked against
its SHA-256 before installation. Setup skips files of the expected size.
To replace a damaged file, move it out of that directory and rerun setup.

Each language pack is loaded on first use and cached for the lifetime of the
backend. Setup only needs TinyLID when multiple languages and detection are
enabled. No network access is needed for dictation.

Source builds fetch the pinned TinyASR Git dependency, whose upstream repository
also contains the full model collection. Allow about 3 GB for Cargo's Git cache
and checkout. The installed binaries use the packs in the data directory.
