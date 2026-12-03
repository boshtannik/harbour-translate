<p align="center">
  <img src="icons/172x172/harbour-translate.png" width="128" alt="harbour-translate icon">
</p>

<h1 align="center">harbour-translate</h1>

<p align="center"><strong>Offline voice translator for Sailfish OS.</strong></p>

Two people pass **one phone** back and
forth: each has a big microphone button labelled with their own language. Hold
it, speak, release — the phrase appears translated in the other person's chat.
Swipe left/right to read either chat; both stay in sync while a phrase is being
processed. Everything runs on the device: no network, no accounts, no cloud.

The language pair is **chosen by the user**, not fixed in code: `ru`, `en`, `fr`,
`de`, `es`, `nl`, `el` are available, and any two of them can talk to each other.
Translation goes directly when a model exists, otherwise through `en` — the
chain is an implementation detail and is never shown in the UI.

## Interface

- **First launch:** choose the two languages, then let the app get ready (the
  word "model" is never shown; only languages and download progress). Progress
  is reported across all sets, for example `2/4 · 37% (48/130 МБ)`, so it never
  jumps back to zero when the next set starts.
- **Main screen:** two chats in one horizontal flickable (swipe to switch), a
  shared spinner while a phrase is being processed, and exactly two push-to-talk
  buttons at the bottom, each labelled with its speaker's language. Instead of
  page dots, a hint such as `← EN` shows which way to swipe and which language
  will open.
- **Speaker icon** on a message starts/stops playback of that message; playback
  is off by default and nothing is spoken automatically. If its voice set was
  deleted, the app downloads just that voice and then plays the message.
- **Pull-down menu:** `History`, `Text translation`, `New chat`, `Languages`,
  `Settings`. Saved conversations keep the language pair they were started with;
  changing languages starts a new session and never rewrites old messages.
- **Text translation:** a separate page for typed text. It uses the same
  language pair and speaks the result on demand, but never writes into chat
  history.
- **History:** long-press a conversation to rename it or delete it. Several
  deletions share one undo countdown; the list is rebuilt only once. The first
  item in the pull-down menu is `Delete all`: it keeps an 8-second undo
  countdown before wiping every conversation.
- **Settings:** lists downloaded sets with their language, kind and size in
  collapsible `Speech recognition`, `Voice` and `Translation` sections, and
  deletes each own set separately (also with an undo countdown). Sets marked
  `shared` belong to `harbour-opencode` and are read-only. The collapsible
  `About` section at the bottom shows the build version.
- **Language dialog:** a standard Sailfish `Dialog` — swipe forward to apply,
  back to cancel. Both pickers show the saved pair on open.

## How it works

```
mic → WAV 16 kHz → whisper (transcription) → OPUS-MT route → translated text
                                                    ↓ (only when the speaker icon is tapped)
                                               piper → WAV → QML MediaPlayer
```

The phrase is stored once; each chat renders only **one** text — the one in that
chat's language. `core/src/catalog.rs` decides which models are needed for the
selected pair, and `core/src/pipeline.rs` builds the route. The supported
languages are the ones for which the catalog has a voice and a route to/from
`en`; adding a language there makes it appear in the picker without QML changes.

The core (`translator-core`) has **no Qt dependency** and is tested with fake
engines on the host:

```sh
cargo test -p translator-core
```

## Building the RPM

The app binary needs Sailfish's Qt5/Silica headers, so it is built in the SDK —
`mbuild.sh` wraps the Docker image used by the other Sailfish projects here:

```sh
sg docker -c "./mbuild.sh"            # debug
sg docker -c "./mbuild.sh --release"  # release
```

The RPM lands in the project root. The spec installs the GUI launcher into
`/usr/bin` and the heavy payload (`whisper-cli`, `piper`) into
`/home/harbour-translate`, reached through the `/usr/libexec/harbour-translate`
symlink (same layout as harbour-opencode/glas).

## Files and downloads

Models are **not** bundled in the RPM (they are hundreds of megabytes and have
their own licenses). On first launch the app downloads only what the chosen
pair needs, via the system `curl`:

| Kind | Example | Source | Size |
|---|---|---|---|
| STT | `whisper-small` (multilingual) | `ggerganov/whisper.cpp` | 488 MB |
| MT | `opus-mt-ru-en` / `opus-mt_tiny_*` | `Helsinki-NLP` | 51–305 MB |
| TTS | one piper voice per selected language | `rhasspy/piper-voices` | 63–77 MB |

Search order: our own `~/.local/share/harbour-translate/models/<id>/` first,
then the `harbour-opencode` cache **read-only** (including its renamed whisper
copy), so an already downloaded model is never fetched twice. A model counts as
present only when all of its files are in place; downloads land in `<name>.part`
and are renamed after the size check. `$HT_MODELS`, `$HT_SHARED_MODELS` and
`$HT_LIBEXEC` override these paths.

Settings live in `~/.config/harbour-translate/settings.json` (language pair and
thread count); conversations in `~/.config/harbour-translate/chats.json`; the
recording and synthesised speech in `~/.cache/harbour-translate/`.

Removing the RPM also removes the app's own models, cache, settings and history
for every user under `/home`. The shared `harbour-opencode` model directory is
never deleted, because it belongs to another application. Upgrades (`$1 != 0`)
keep all user data.

## Notes

- STT uses **transcription** (`-l <language>`), not whisper's own translation
  mode: the original text stays available and OPUS-MT gives better results.
- Piper on the device is 1.2, which rejects voices with multi-codepoint
  `phoneme_id_map` entries (several `medium` voices, including Italian). The
  voices in the catalog were checked against that constraint.
- Voice licenses are recorded next to each entry in `core/src/catalog.rs`;
  check them before publishing a build to OpenRepos (`ru_RU-irina-medium` has
  `License: Unknown` in its model card).
- Recording goes through `parec` (the SDK target has no `alsa-devel`, so `cpal`
  cannot be built).

## Status

- [x] Offline STT → MT → text pipeline, host-tested core without Qt.
- [x] User-selectable language pairs, direct/pivot routes, on-demand files.
- [x] Two chats with swipe, shared spinner, two labelled PTT buttons.
- [x] Saved sessions, History screen, read-only chat playback.
- [x] Speaker icon for on-demand playback (silent by default).
- [ ] UI translations and the OpenRepos listing.

## License

MIT — see [LICENSE](LICENSE). Models keep their own licenses, listed in
`core/src/catalog.rs`.
