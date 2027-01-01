# Echoic for the desktop

[Download](https://echoic.ddhigh.com/#download) for macOS and Windows.

![Practising a sentence](./docs/practice-en.gif)

Listen to a sentence, repeat it, and see which sounds to fix. Lessons are in English; the interface
is in English, Simplified and Traditional Chinese, Japanese and Korean. Audio is processed on your
computer: no account, no server, recordings never leave it. The app goes online only for lessons,
for the models and, once a day unless you turn it off, to ask GitHub for a newer version.

Written in Rust with [GPUI](https://gpui.rs); there is no web view.

## Run

```bash
cargo run                    # development
scripts/bundle-macos.sh      # dist/macos-arm64/Echoic.app and a disk image; needs librsvg for the icon
```

macOS only grants the microphone to an app bundle, so record with that one.

The first start leads through downloading the two models (318 MB for scoring, 148 MB for recognising
speech), testing the microphone and a short built-in lesson. The models can also be fetched by hand
and added under Settings, "Install manually". Lessons, recordings and models live in
`~/Library/Application Support/Echoic` on macOS and `%LOCALAPPDATA%\Echoic` on Windows.

## Translations

The texts are in `assets/locales`, one file per language with the same keys. `{n}` is a value and
`{n:day/days}` a word that depends on it. The tests compare the files with each other and the code.

## Releases

The app looks for releases tagged `desktop-v1.2.3`; other tags belong to the web version. The number
is the `version` in `Cargo.toml`. A release carries two disk images and two Windows archives.

## Check

```bash
cargo test --lib
scripts/licenses.py                                            # refresh the lists of licences, refuse GPL
ECHOIC_DATA=<dir> cargo run --example lesson "show your hand"  # a real episode, end to end
ECHOIC_DATA=<dir> ECHOIC_FAKE_MIC=<wav> cargo run --example shots -- <out> [width] [light|dark] [language] [pages]  # draw every page, silently
ECHOIC_DATA=<dir> ECHOIC_FAKE_MIC=<wav> scripts/demo.sh <lesson id> <sentence> en docs/practice-en.gif  # the film above; needs ffmpeg
```

## How scoring works

1. wav2vec2 gives the probability of every sound in every 20 ms of the recording.
2. The sentence's sounds come from CMUdict, including ordinary American variants.
3. Forced alignment finds where each sound is; its average probability becomes the score.
4. A sound far below normal is marked wrong. On 500 people-labelled sentences from speechocean762 this
   finds 83% of wrong words and wrongly flags 17% of good ones.

## Building for Intel Macs

```sh
rustup target add x86_64-apple-darwin
scripts/bundle-macos.sh x64   # dist/echoic-macos-x64.dmg
source scripts/intel-mac.sh && cargo test --lib --target x86_64-apple-darwin   # under Rosetta
```

The ort crate has no ONNX Runtime for Intel Macs, so the script downloads 1.23.2, the last version
Microsoft built for them. It cannot run the scoring model the other builds use; the app downloads
`model_uint8.onnx` from the same place instead.

## Building for Windows on a Mac

Needs `cargo install cargo-xwin`, `brew install llvm@21 lld@21`, and
`rustup target add aarch64-pc-windows-msvc x86_64-pc-windows-msvc`. The first run downloads
Microsoft's headers and libraries (about 1 GB on disk), whose licence you have to accept.

```sh
scripts/bundle-windows.sh arm64 x64   # dist/echoic-windows-<arch>.zip
```

GPUI's shaders can only be compiled on Windows. `scripts/shaders.ps1` does it with what comes with
Windows; the 16 files are in `assets/shaders` and change only with the version of GPUI. The x64
build needs a processor with AVX2; Windows on Arm, which may not emulate it, needs the arm64 build.
Reminders are not available on Windows yet.
