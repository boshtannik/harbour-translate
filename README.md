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

- **First launch and preparation:** choose the two languages, then the app shows
  exactly which offline components are missing (speech recognition, voices,
  translation), their total size, a progress bar and a clear **Download** button.
  Downloads only fetch what the current mode needs: voice chat needs STT +
  voices + translation, text translation only needs the MT models for the typed
  direction, and the speaker icon downloads only that language's voice.
- **Main screen:** two chats in one horizontal flickable, with clearly labelled
  language tabs above them showing which chat is active; tap a tab or swipe to
  switch. A shared spinner shows while a phrase is being processed, and two
  push-to-talk buttons at the bottom are labelled with their speaker's language.
- **Speaker icon** on a message starts/stops playback of that message; playback
  is off by default and nothing is spoken automatically. If its voice set was
  deleted, the app downloads just that voice and then plays the message.
- **Pull-down menu:** `History`, `Text translation`, `New chat`, `Settings`.
  `Languages` was removed: changing languages is done through `New chat`, so
  there is no duplicate entry. Saved conversations keep the language pair they
  were started with; changing languages starts a new session and never rewrites
  old messages.
- **Text translation:** a separate page for typed text. The swap button sits to
  the right of the language selectors with an exchange icon, and the input has a
  plain **Clear** button instead of a tiny floating cross. The page speaks the
  result on demand but never writes into chat history. It shows its own
  preparation card listing only the translation models needed for the selected
  direction.
- **History:** searchable by conversation title, language names, original text
  and translation. Long-press a conversation to rename it or delete it. Several
  deletions share one undo countdown; the list is rebuilt only once. The first
  item in the pull-down menu is `Delete all`: it keeps an 8-second undo
  countdown before wiping every conversation.
- **Settings / model management:** shows total storage used and current-pair
  status, with the same preparation card when something is missing. Available
  **speech recognition** engines can be selected (fast/compact Tiny and Base Q5,
  Small Q5 recommended, Small full and Medium Q5 for best quality/slower);
  downloaded voices and translation sets are shown in collapsible sections with
  their language, size, `Needed for the current languages` marker, and deletion
  controls with undo. Sets marked `shared` belong to `harbour-opencode` and are
  read-only. The collapsible `About` section at the bottom shows the build
  version.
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
sg docker -c "./mbuild.sh"                              # debug aarch64
sg docker -c "./mbuild.sh --release"                    # release aarch64
sg docker -c "./mbuild.sh --release --armv7hl"          # release 32-bit ARM
sg docker -c "./mbuild.sh --release --both"             # both arches, one Release
sg docker -c "./mbuild.sh --release --fast"             # faster dev release (no LTO)
```

Both architectures are supported: the Rust app and `whisper-cli` are built for
the target CPU, and Piper uses the matching prebuilt release (`aarch64` or
`armv7l`) from the cache. Models are architecture-independent.

Builds are cached under `~/.cache/harbour-translate-sailfish` (Cargo target,
whisper.cpp sources/objects and Piper binaries per architecture). The RPM
version is read from `/usr/share/harbour-translate/version` at runtime, so
bumping `Release` or changing QML does not force a Rust relink; use `--fast`
for quick Rust iteration without LTO.

The RPM lands in the project root. The spec installs the GUI launcher into
`/usr/bin` and the heavy payload (`whisper-cli`, `piper`) into
`/home/harbour-translate`, reached through the `/usr/libexec/harbour-translate`
symlink (same layout as harbour-opencode/glas).

## Files and downloads

Models are **not** bundled in the RPM (they are hundreds of megabytes and have
their own licenses). On first launch the app downloads only what the chosen
pair needs, via the system `curl`:

| Kind | Example | Source |
|---|---|---|
| STT | `whisper-tiny-q5_1` / `base-q5_1` / `small-q5_1` / `small` / `medium-q5_0` (multilingual; selectable in Settings) | `ggerganov/whisper.cpp` |
| MT | `opus-mt-ru-en` / `opus-mt_tiny_*` | `Helsinki-NLP` |
| TTS | one piper voice per selected language | `rhasspy/piper-voices` |

Search order: our own `~/.local/share/harbour-translate/models/<id>/` first,
then the `harbour-opencode` cache **read-only** (including its renamed whisper
copy), so an already downloaded model is never fetched twice. A model counts as
present only when all of its files are in place; downloads land in `<name>.part`
and are renamed after curl succeeds. File sizes and names are not hardcoded:
sizes come from the server's `Content-Length` and names from the URL; catalog
URLs are pinned to immutable upstream commits so updates cannot break an
existing install. `$HT_MODELS`, `$HT_SHARED_MODELS` and `$HT_LIBEXEC` override
these paths.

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
- [x] Two chats with swipe/tabs, shared spinner, two labelled PTT buttons.
- [x] Saved sessions, searchable History screen, read-only chat playback.
- [x] Speaker icon for on-demand playback (silent by default), downloading only
      the missing voice.
- [x] Clear preparation/download UX with component list, progress bar and
      mode-specific downloads; Settings model management with selectable STT
      models and storage summary.
- [x] armv7hl (32-bit ARM) build support alongside aarch64.
- [ ] UI translations and the OpenRepos listing.

## License

MIT — see [LICENSE](LICENSE). Models keep their own licenses, listed in
`core/src/catalog.rs`.
