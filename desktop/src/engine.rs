//! The speech models: where they live, how to get them, and when to load them.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

use crate::{
    asr::Sentence,
    audio::{LESSON_RATE, MODEL_RATE, resample},
    model::PhonemeModel,
    net::{self, Progress},
    score::{Report, Scorer},
    tr,
};

pub struct ModelFile {
    pub name: &'static str,
    path: &'static str,
    pub size: u64,
    sha256: &'static str,
}

#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
const SOUNDS: ModelFile = ModelFile {
    name: "model_int8.onnx",
    path: "onnx-community/wav2vec2-lv-60-espeak-cv-ft-ONNX/resolve/main/onnx/model_int8.onnx",
    size: 317_712_780,
    sha256: "74174710e34035bbb7f611601d016c32fc575de7a6f53b1078107dc10a84e7ae",
};

/// The last ONNX Runtime for Intel Macs cannot run convolutions with signed weights.
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const SOUNDS: ModelFile = ModelFile {
    name: "model_uint8.onnx",
    path: "onnx-community/wav2vec2-lv-60-espeak-cv-ft-ONNX/resolve/main/onnx/model_uint8.onnx",
    size: 317_712_852,
    sha256: "3d1479b5c70836645a4310902479f7f7e8bbc8c16c58745d918804f4f6f9d120",
};

/// Listens to a recording and judges every sound.
pub const SCORING: [ModelFile; 2] = [
    SOUNDS,
    ModelFile {
        name: "vocab.json",
        path: "onnx-community/wav2vec2-lv-60-espeak-cv-ft-ONNX/resolve/main/vocab.json",
        size: 4_637,
        sha256: "d732ab2456c0c017930001dc9af0b41b3b93d25b2eb9740bf9d925508d7d87d0",
    },
];

/// Writes down what a lesson says, so it can be cut into sentences.
pub const LISTENING: [ModelFile; 1] = [ModelFile {
    name: "ggml-base.en.bin",
    path: "ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
    size: 147_964_211,
    sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
}];

/// How long the scoring model stays in memory after its last use.
const IDLE: Duration = Duration::from_secs(180);

struct Loaded {
    scorer: Scorer,
    used: Instant,
}

#[derive(Clone)]
pub struct Engine {
    dir: PathBuf,
    loaded: Arc<Mutex<Option<Loaded>>>,
}

impl Engine {
    pub fn new(models: PathBuf) -> Self {
        Self {
            dir: models,
            loaded: Arc::default(),
        }
    }

    pub fn has(&self, files: &[ModelFile]) -> bool {
        files
            .iter()
            .all(|f| std::fs::metadata(self.dir.join(f.name)).is_ok_and(|m| m.len() == f.size))
    }

    pub fn listening_model(&self) -> PathBuf {
        self.dir.join(LISTENING[0].name)
    }

    /// Blocks until every file is there. `mirror` helps where huggingface.co is unreachable.
    pub fn download(&self, files: &[ModelFile], mirror: bool, progress: &Progress) -> Result<()> {
        for file in files {
            if self.has(std::slice::from_ref(file)) {
                continue;
            }
            let fetched = self.dir.join(format!("{}.new", file.name));
            net::download(
                &Self::link(file, mirror),
                &fetched,
                Some(file.size),
                progress,
            )?;
            if digest(&fetched)? != file.sha256 {
                std::fs::remove_file(&fetched)?;
                anyhow::bail!("{}", tr!("error.model_incomplete"));
            }
            std::fs::rename(&fetched, self.dir.join(file.name))?;
        }
        Ok(())
    }

    /// Where a file can be fetched by hand.
    pub fn link(file: &ModelFile, mirror: bool) -> String {
        format!("{}/{}", host(mirror), file.path)
    }

    /// Check that files put in the models folder by hand are what they should be.
    /// A wrong one is renamed, or its size alone would make it pass for the model later.
    pub fn verify(&self, files: &[ModelFile]) -> Result<()> {
        for file in files {
            let path = self.dir.join(file.name);
            if digest(&path)? != file.sha256 {
                std::fs::rename(&path, self.dir.join(format!("{}.wrong", file.name)))?;
                anyhow::bail!("{}", tr!("error.model_wrong", name = file.name));
            }
        }
        Ok(())
    }

    /// Copy files the user downloaded into place, whatever they are called now.
    pub fn install(&self, files: &[ModelFile], picked: &[PathBuf]) -> Result<()> {
        for path in picked {
            let name = path
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            let size = std::fs::metadata(path)
                .with_context(|| tr!("error.unreadable", name = name))?
                .len();
            let file = files
                .iter()
                .find(|f| f.size == size)
                .with_context(|| tr!("error.model_unknown", name = name))?;
            ensure!(
                digest(path)? == file.sha256,
                "{}",
                tr!("error.model_wrong", name = name)
            );
            let dest = self.dir.join(file.name);
            if path.canonicalize().ok() == dest.canonicalize().ok() {
                continue;
            }
            // Copy first and rename after, so a full disk never leaves half a model.
            let fresh = self.dir.join(format!("{}.copy", file.name));
            let copied = std::fs::copy(path, &fresh).and_then(|_| std::fs::rename(&fresh, &dest));
            if copied.is_err() {
                let _ = std::fs::remove_file(&fresh);
            }
            copied.context(tr!("error.model_copy"))?;
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Option<Loaded>> {
        self.loaded.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Blocks for a second or so. `samples` are at `LESSON_RATE`.
    pub fn score(&self, samples: &[f32], text: &str) -> Result<Report> {
        // Longer recordings would need gigabytes of memory.
        const LIMIT: usize = 30 * LESSON_RATE as usize;
        ensure!(samples.len() <= LIMIT, "{}", tr!("error.too_long"));
        let samples = resample(samples, LESSON_RATE, MODEL_RATE);
        let mut slot = self.lock();
        let loaded = match &mut *slot {
            Some(loaded) => loaded,
            empty => empty.insert(Loaded {
                scorer: self.load().context(tr!("error.scoring_model"))?,
                used: Instant::now(),
            }),
        };
        let report = loaded.scorer.score(&samples, text);
        loaded.used = Instant::now();
        report
    }

    /// Cut opening music and the like off sentences that last far longer than their words.
    /// Loudness cannot tell music from speech, but the scoring model can.
    pub fn tighten(&self, lesson: &[f32], sentences: &mut [Sentence]) {
        for s in sentences {
            let words = s.text.split_whitespace().count() as f64;
            let at = |t: f64| ((t * LESSON_RATE as f64) as usize).min(lesson.len());
            if s.end - s.start < words * 0.7 + 3.0 {
                continue;
            }
            // When this fails the sentence is merely longer than it should be.
            let Ok(report) = self.score(&lesson[at(s.start)..at(s.end)], &s.text) else {
                continue;
            };
            let mut heard = report
                .words
                .iter()
                .filter(|w| w.score.is_some_and(|s| s > 60.0));
            if let Some(first) = heard.next() {
                let last = heard.next_back().unwrap_or(first);
                let end = s.start + last.end + 0.3;
                s.start += (first.start - 0.15).max(0.0);
                s.end = end.min(s.end);
            }
        }
    }

    fn load(&self) -> Result<Scorer> {
        let model = PhonemeModel::load(
            &self.dir.join(SCORING[0].name),
            &self.dir.join(SCORING[1].name),
            4,
        )?;
        Ok(Scorer::new(model))
    }

    /// Give the memory back when nobody has practised for a while.
    pub fn unload_if_idle(&self) {
        if let Ok(mut slot) = self.loaded.try_lock()
            && slot.as_ref().is_some_and(|l| l.used.elapsed() > IDLE)
        {
            *slot = None;
        }
    }
}

fn host(mirror: bool) -> &'static str {
    if mirror {
        "https://hf-mirror.com"
    } else {
        "https://huggingface.co"
    }
}

fn digest(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_files_picked_by_hand_and_refuses_wrong_ones() {
        let dir = std::env::temp_dir().join(format!("echoic-install-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("models")).unwrap();
        let engine = Engine::new(dir.join("models"));
        let files = [ModelFile {
            name: "model.bin",
            path: "a/b",
            size: 5,
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        }];
        let put = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        assert!(engine.install(&files, &[put("short", "hi")]).is_err());
        assert!(engine.install(&files, &[put("other", "HELLO")]).is_err());
        assert!(!engine.has(&files));
        // Browsers rename files; the content decides.
        let picked = put("model (1).bin", "hello");
        engine
            .install(&files, std::slice::from_ref(&picked))
            .unwrap();
        assert!(engine.has(&files) && picked.exists());
        engine.verify(&files).unwrap();
        // Picking the installed file itself must not harm it.
        engine
            .install(&files, &[dir.join("models/model.bin")])
            .unwrap();
        engine.verify(&files).unwrap();
        // The right size but not the right content.
        put("models/model.bin", "HELLO");
        assert!(engine.verify(&files).is_err());
        assert!(!engine.has(&files) && dir.join("models/model.bin.wrong").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
