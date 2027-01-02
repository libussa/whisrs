# Offline dictation with TinyASR

1. Run `whisrs setup`, choose `local-tinyasr` and select the languages you use.
2. Select `auto` on the language step. Press Enter to download missing packs.
3. Finish setup and run `whisrs restart`. Bind `whisrs toggle` to a desktop shortcut.
   On KDE Plasma, add a command in System Settings → Keyboard → Shortcuts.
4. To see the draft while speaking, set up [IBus or Fcitx 5](configuration.md#typing).
   With ordinary typing, the text appears once at stop.

The daemon runs TinyASR directly on the CPU.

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
If the second pass returns no text, whisrs uses the finalized live transcript
only when both passes used the same language.
Set `second_pass = false` to finalize the live session instead. Both modes
automatically stop recording at five minutes and deliver the transcript,
even with silence detection off. Start a new dictation to continue.
TinyPar adds line and paragraph breaks to longer dictations at finalization
in either mode. Short dictations stay on one line. Run setup again to install
TinyPar if you already have the language packs.
Streaming skips LLM cleanup.
Use a separate recording backend for meeting tracks.

## Acronyms and names

Add terms to the existing `[general]` section or put one per line in
[`vocabulary.txt`](configuration.md#the-vocabulary-file).

```toml
[general]
vocabulary = ["AI", "KDE", "GPU", "Claude Code"]
```

TinyASR uses each entry as one phrase during live re-decoding and the second
pass. Put the most important terms first. The engine considers up to 64
phrases and skips entries it cannot encode in 12 tokens or fewer. A hint
can improve recognition without guaranteeing exact spelling or capitalization.
Use [word replacements](configuration.md#word-replacements) for consistent corrections.

With vocabulary set, words of 3 to 32 characters from `[general] prompt` fill
any remaining slots. With only a prompt, TinyASR automatically picks uncommon
words from the text. Command mode skips both hints.

## Model files

Setup downloads pinned files from Hugging Face into
`$XDG_DATA_HOME/whisrs/models/tinyasr/<sha256>/<filename>`. The data directory
defaults to `~/.local/share`. Setup checks the SHA-256 of each compressed file
before installation. After a model update, rerun `whisrs setup` to download
changed packs. Unchanged packs are reused. Files directly under `tinyasr/`
are ignored. To replace a damaged file, move it out of its hash directory
and rerun setup.

Each language pack is loaded on first use and cached for the lifetime of the
backend. Setup only needs TinyLID when multiple languages and detection are
enabled. No network access is needed for dictation.

Source builds fetch the pinned TinyASR engine from crates.io. Only setup
downloads model files.
