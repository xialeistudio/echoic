# Changelog

All notable changes to this project will be documented in this file.

## [Web, unreleased]

### Added
- **Self-hosting setup** — `docker-compose.selfhost.yml` puts Caddy in front of Echoic, with HTTPS and a password, and does not publish port 8000. The README now says which setup suits which use

## [Desktop 0.1.4] - 2027-01-01

### Added
- **Textbook phonetic symbols** — the symbols taught in Chinese schools, such as /nəʊ/ for *know*, are the default when the interface is in Simplified Chinese; Settings switches between them and American IPA. Scores are not affected
- Stress marks in words of more than one syllable
- Downloads use the proxy set in the system's network settings; before, only the `HTTPS_PROXY` variable worked
- macOS: the Echoic menu now has About, Check for Updates, Settings (⌘,) and the usual Hide entries

## [Desktop 0.1.3] - 2027-01-01

### Added
- **Build for Intel Macs** with macOS 13.4 or later. It is a separate download and uses an unsigned variant of the scoring model; a word's score differs from the other builds by about 3 points on average, without getting worse at telling good words from wrong ones. Tested under Rosetta only, not yet on a real Intel Mac

## [Desktop 0.1.2] - 2027-01-01

### Security
- Audio files with an extremely low sample rate are refused; a small one could fill the disk. A lesson can be at most 12 hours long

## [Desktop 0.1.1] - 2027-01-01

### Security
- BBC episodes were fetched over an unencrypted connection after a redirect; every connection is now encrypted, and a download is limited to 1 GB
- A wrong model file put in the models folder by hand is set aside instead of being used after the warning
- Audio files with a nonsensical sample rate are refused; they could use up the memory

## [Desktop 0.1.0] - 2027-01-01

First release of the desktop app, tagged `desktop-v0.1.0`. The web version is unchanged.

### Added
- **Desktop app for macOS and Windows** in `desktop/`, written in Rust with GPUI; recognition and scoring run on the computer, without Docker, a server or an account. English lessons only
- Sentence practice with scores per word and sound, hints for the sounds to work on, and drills for one sound across lessons
- Lessons from VOA and BBC Learning English, or from your own audio files
- Daily goal, streak, practice calendar; light and dark appearance; interface in five languages

## [1.7.0] - 2026-05-19

### Added
- **Re-run ASR** — new `POST /audio/{id}/asr` endpoint re-triggers transcription on any existing audio file; exposed as a per-row button (with spinner) in the Audio Library table
- **Smart sentence merging** — ASR pipeline now groups VAD fragments into complete sentences using punctuation detection (`_SENTENCE_END`) with a min-word guard and a max-word cap, then pads each clip with ±150 ms of silence; segment-level acoustic boundaries are used for clip edges (more accurate than word-level CTC timestamps)
- **Score calibration** — raw CTC forced-alignment scores (typically 30–60% for correct pronunciation) are remapped via a 0.25 power transform to a more intuitive 0–100 display range (~74–88% for correct pronunciation); threshold for presence detection remains on the pre-calibration scale

### Changed
- ASR backend now uses `faster_whisper` directly (VAD filter + word timestamps enabled) instead of going through the `whisperx` wrapper; removes the `whisperx.load_align_model` call at startup and the `whisperx.align` post-processing step
- Alignment service filters out characters absent from the model vocabulary (digits, symbols) before running CTC forced alignment, preventing silent failures on mixed-content transcripts

### Fixed
- Alignment no longer crashes on audio whose transcript contains characters outside the Wav2Vec2 vocabulary

## [1.6.0] - 2026-05-04

### Added
- **Oral Practice module** — dedicated speaking practice with three question types:
  - **Read Aloud** — LLM generates a passage; phoneme-level scoring (accuracy, fluency, completeness) via forced alignment against the reference text
  - **Situational** — LLM generates a scenario prompt; ASR transcription + LLM content scoring (score, feedback, highlights)
  - **Monologue** — open-ended topic speaking; same ASR + LLM scoring pipeline
- **Multi-language oral practice** — language-specific ASR, alignment, and phoneme-scoring services are created and cached per practice language; supports en, ja, ko, fr, de, es, it, pt, ru (language-specific alignment models downloaded automatically by whisperx on first use)
- **Stop → Review → Score / Re-record** — stopping a recording no longer immediately submits; a confirmation step lets users re-record unsatisfactory takes before scoring
- **Breadcrumb navigation** for inner practice pages (`Oral Practice › Read Aloud`)
- **Recent attempts** panel on the oral home page with score and timestamp per attempt

### Fixed
- Oral practice scores were all zero when the practice language differed from the backend's configured language (`SCORING__PHONEME__LANGUAGE`): scoring now selects a language-appropriate phonemizer backend per request
- Language code mapping added for espeak: `en → en-us`, `fr → fr-fr`, `zh → cmn`
- Fluency score formula normalised by word count (previously cumulative penalty caused multi-word passages to score near zero)
- Alignment falls back gracefully (scores all reference words via CTC forced alignment) when word-level alignment is unavailable for a given language

### Changed
- Removed **Picture Description** and **Quick Response** practice types (incomplete implementation)
- Oral practice now supports **en, ja, ko, fr, de, es, it, pt, ru** without any `.env` change — language is selected per session in the UI
- Top-level pages (Oral Practice home, Settings, Gallery) no longer show a redundant title header; page context is conveyed by the sidebar
- Gallery and Settings page title styling unified with the rest of the app

## [1.5.0] - 2026-04-17

### Added
- **Japanese learning support** — full pipeline (ASR → alignment → phoneme scoring) now works for Japanese (`ja`); alignment uses `jonatasgrosman/wav2vec2-large-xlsr-53-japanese` via whisperx, phoneme scoring uses espeak `ja`
- Configure via:
  ```env
  ASR__WHISPERX__LANGUAGE=ja
  ALIGNMENT__WAV2VEC2__LANGUAGE=ja
  SCORING__PHONEME__LANGUAGE=ja
  ```

### Fixed
- `phoneme.py` `_display_word` and `_normalize_text` regexes changed from `[^A-Za-z']` to Unicode-aware `[^\w']` so CJK characters are not stripped
- `wav2vec2.py` text cleaning regexes updated to Unicode-aware `\W`/`\w` for consistency

## [1.4.0] - 2026-04-17

### Added
- **French and German learning support** — full pipeline (ASR → alignment → phoneme scoring) now works for French (`fr`) and German (`de`); configure via `ASR__WHISPERX__LANGUAGE`, `ALIGNMENT__WAV2VEC2__LANGUAGE`, and `SCORING__PHONEME__LANGUAGE`
- **Language badge** — audio language shown as a pill badge in the library list and practice page breadcrumb
- **Language filter** — select dropdown in the audio library to filter by language (shown only when multiple languages are present)
- **French UI** (`fr`) and **German UI** (`de`) interface language options
- **Multilingual README** — separate README files for 7 languages (EN / 简体中文 / 繁體中文 / 日本語 / 한국어 / Français / Deutsch)

### Fixed
- Wav2vec2 alignment text cleaning now uses Unicode-aware regex (`\w`) to handle accented characters in French and German
- French espeak language code is `fr-fr` (not `fr`) — `fr` causes a `RuntimeError` in phonemizer

## [1.3.0] - 2026-04-14

### Added
- **Content Gallery** — browse and import curated VOA Learning English and BBC Learning English episodes directly from the app
- **Sentence mastered toggle** — mark sentences as mastered to hide them from the list; practice count badge shown per sentence
- **Sentence search** — filter sentences by text within any audio file
- **Word error review** — aggregate word accuracy across all practice sessions, sorted worst-first
- **Playback speed persistence** — selected speed saved to localStorage and restored on next visit
- **Overview overhaul** — stat cards now show average score alongside practice count; new streak (consecutive days) counter with flame indicator; fixed date locale to respect app language setting
- **Japanese UI** (`ja`) and **Korean UI** (`ko`) interface language options
- Demo GIF added to README

### Fixed
- Pronunciation assessment button in the More dropdown closed the menu without executing — changed `onSelect` to `onClick` (base-ui API)
- Assessment menu item now keeps the dropdown open during scoring (`closeOnClick={false}`)
- Date format in Recent Practice list was hardcoded to `zh-CN` regardless of selected language

## [1.2.0] - 2026-04-13

### Added
- Docker Compose support: `docker compose up` for one-command local deployment
- Multi-stage Dockerfile (Node.js frontend build + Python backend)
- HuggingFace model cache and storage persisted via Docker volumes

## [1.1.0] - 2026-04-13

### Added
- Ollama backend support for local LLM inference (no API key required)
- `LLM__BACKEND=ollama` configuration with `BASE_URL`, `MODEL`, `NUM_CTX`, and `THINK` options
- `num_ctx` config to cap KV cache memory (default 512, sufficient for sentence analysis)
- `think` config to toggle qwen3.5 thinking mode (default false)

### Fixed
- LLM availability check was hardcoded to OpenAI; now correctly allows Ollama backend without an API key
- Sentence analysis result lost after switching sentences and returning — now persisted in local state

## [1.0.0] - 2026-04-06

### Added
- Initial release
