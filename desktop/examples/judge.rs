//! Score labelled recordings and print one JSON line per word, to choose thresholds.
//! Usage: cargo run --example judge -- <items.jsonl> <every nth>

use std::io::BufRead;

use echoic::{audio, engine::Engine, store::Store};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let step: usize = args[2].parse()?;
    let engine = Engine::new(Store::default_dir()?.join("models"));
    let file = std::io::BufReader::new(std::fs::File::open(&args[1])?);
    for line in file.lines().step_by(step) {
        let item: serde_json::Value = serde_json::from_str(&line?)?;
        let mut wav = hound::WavReader::open(item["audio"].as_str().unwrap_or(""))?;
        let samples: Vec<f32> = wav
            .samples::<i16>()
            .map(|s| s.map(|s| s as f32 / 32768.0))
            .collect::<Result<_, _>>()?;
        let samples = audio::resample(&samples, wav.spec().sample_rate, audio::LESSON_RATE);
        let report = engine.score(&samples, item["text"].as_str().unwrap_or(""))?;
        for (word, label) in report.words.iter().zip(item["words"].as_array().unwrap()) {
            println!("{}", serde_json::json!({"w": word, "l": label}));
        }
    }
    Ok(())
}
