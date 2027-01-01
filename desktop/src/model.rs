use std::{collections::HashMap, fs, path::Path, sync::Mutex};

use anyhow::{Context, Result, anyhow, ensure};
use ort::{
    environment::Environment,
    ep,
    session::{Session, builder::GraphOptimizationLevel},
    value::TensorRef,
};

pub struct PhonemeModel {
    session: Session,
    vocab: HashMap<String, usize>,
    pub blank: usize,
}

pub struct LogProbs {
    pub data: Vec<f32>,
    pub classes: usize,
}

impl LogProbs {
    pub fn frames(&self) -> usize {
        self.data.len() / self.classes
    }
}

impl PhonemeModel {
    pub fn load(model: &Path, vocab: &Path, threads: usize) -> Result<Self> {
        let vocab: HashMap<String, usize> = serde_json::from_str(
            &fs::read_to_string(vocab)
                .with_context(|| format!("cannot read {}", vocab.display()))?,
        )?;
        let blank = *vocab
            .get("<pad>")
            .context("vocabulary has no <pad> token")?;

        let env = environment()?;
        // Builder errors carry the builder itself, which anyhow cannot hold.
        let mut builder = Session::builder(&env)?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| anyhow!("{e}"))?
            .with_intra_threads(threads)
            .map_err(|e| anyhow!("{e}"))?
            // Recordings differ in length, so reusing buffers between runs only wastes memory.
            .with_memory_pattern(false)
            .map_err(|e| anyhow!("{e}"))?
            .with_execution_providers([ep::CPU::default().with_arena_allocator(false).build()])
            .map_err(|e| anyhow!("{e}"))?;
        let session = builder
            .commit_from_file(model)
            .with_context(|| format!("cannot load {}", model.display()))?;
        Ok(Self {
            session,
            vocab,
            blank,
        })
    }

    pub fn token(&self, phone: &str) -> Option<usize> {
        self.vocab.get(phone).copied()
    }

    /// Run the acoustic model on 16 kHz mono audio.
    pub fn log_probs(&mut self, samples: &[f32]) -> Result<LogProbs> {
        // wav2vec2 needs 400 samples (25 ms) for a single output frame.
        ensure!(samples.len() >= 400, "recording is too short");
        let input = normalize(samples);
        let tensor = TensorRef::from_array_view(([1usize, input.len()], input.as_slice()))?;
        let outputs = self.session.run(ort::inputs![tensor])?;
        let (shape, logits) = outputs[0].try_extract_tensor::<f32>()?;
        let classes = *shape.last().context("model returned a scalar")? as usize;
        let mut data = logits.to_vec();
        data.chunks_exact_mut(classes).for_each(log_softmax);
        Ok(LogProbs { data, classes })
    }
}

/// ONNX Runtime allows one environment per process, so it must outlive any single model:
/// otherwise unloading a model to free memory would make it impossible to load again.
fn environment() -> Result<Environment> {
    static ENVIRONMENT: Mutex<Option<Environment>> = Mutex::new(None);
    let mut slot = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(env) = &*slot {
        return Ok(env.clone());
    }
    let env = ort::init().build()?;
    Ok(slot.insert(env).clone())
}

/// Zero mean, unit variance: what `Wav2Vec2FeatureExtractor` does.
fn normalize(samples: &[f32]) -> Vec<f32> {
    let n = samples.len() as f64;
    let mean = samples.iter().map(|&s| s as f64).sum::<f64>() / n;
    let var = samples
        .iter()
        .map(|&s| (s as f64 - mean).powi(2))
        .sum::<f64>()
        / n;
    let scale = 1.0 / (var + 1e-7).sqrt();
    samples
        .iter()
        .map(|&s| ((s as f64 - mean) * scale) as f32)
        .collect()
}

fn log_softmax(row: &mut [f32]) {
    // Shift by the maximum first: large logits would otherwise overflow or lose precision.
    let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    row.iter_mut().for_each(|x| *x -= max);
    let log_sum = row.iter().map(|x| x.exp()).sum::<f32>().ln();
    row.iter_mut().for_each(|x| *x -= log_sum);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_softmax_sums_to_one() {
        let mut row = [1000.0, 1001.0, 999.0];
        log_softmax(&mut row);
        assert!((row.iter().map(|x| x.exp()).sum::<f32>() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn normalize_handles_silence() {
        assert!(normalize(&[0.0; 500]).iter().all(|x| *x == 0.0));
    }
}
