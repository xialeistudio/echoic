//! Turning a lesson into sentences.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::{
    audio::{MODEL_RATE, level, quietest},
    tr,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sentence {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// `samples` must be at `MODEL_RATE`. `progress` receives 0..=100.
pub fn transcribe(
    model: &Path,
    samples: &[f32],
    progress: impl FnMut(i32) + 'static,
) -> Result<Vec<Sentence>> {
    whisper_rs::install_logging_hooks();
    let context = WhisperContext::new_with_params(model, WhisperContextParameters::default())
        .context(tr!("error.listening_model"))?;
    let mut state = context.create_state()?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("en"));
    // Leave most of the machine to everything else the user is doing.
    params.set_n_threads(4);
    params.set_token_timestamps(true);
    // One segment per word: that is how whisper.cpp reports word times.
    params.set_max_len(1);
    params.set_split_on_word(true);
    params.set_suppress_nst(true);
    params.set_print_progress(false);
    params.set_print_special(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_progress_callback_safe(progress);
    state.full(params, samples)?;

    let mut words = Vec::new();
    for segment in state.as_iter() {
        let text = segment.to_str_lossy()?.trim().to_owned();
        if !text.is_empty() {
            words.push(Word {
                text,
                start: segment.start_timestamp() as f64 / 100.0,
                end: segment.end_timestamp() as f64 / 100.0,
            });
        }
    }
    Ok(cut_in_silence(to_sentences(&words), samples))
}

const MIN_WORDS: usize = 3;
const MAX_WORDS: usize = 24;
/// Past this length a comma is a good enough place to breathe.
const LONG: usize = 14;

fn to_sentences(words: &[Word]) -> Vec<Sentence> {
    let mut sentences = Vec::new();
    let mut current: Vec<&Word> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        current.push(word);
        let bare = word.text.trim_end_matches(['"', '\'', '”', '’', ')']);
        let next_is_capital = words
            .get(i + 1)
            .and_then(|w| w.text.chars().find(|c| c.is_alphanumeric()))
            .is_none_or(|c| !c.is_lowercase());
        let stop = bare.ends_with(['.', '?', '!']) && !is_abbreviation(bare) && next_is_capital;
        let breath = current.len() >= LONG && bare.ends_with([',', ';', ':']);
        if (stop && current.len() >= MIN_WORDS) || breath || current.len() >= MAX_WORDS {
            sentences.push(join(&current));
            current.clear();
        }
    }
    if !current.is_empty() {
        match sentences.last_mut() {
            // Two leftover words are not worth a sentence of their own.
            Some(last) if current.len() < MIN_WORDS => {
                let tail = join(&current);
                last.text = format!("{} {}", last.text, tail.text);
                last.end = tail.end;
            }
            _ => sentences.push(join(&current)),
        }
    }
    sentences
}

fn is_abbreviation(word: &str) -> bool {
    let word = word.trim_start_matches(['"', '“', '(']);
    matches!(
        word,
        "Mr." | "Mrs." | "Ms." | "Dr." | "St." | "Prof." | "Jr." | "Sr." | "vs." | "etc."
    ) || (word.len() == 2 && word.starts_with(|c: char| c.is_ascii_uppercase()) && word != "I.")
}

fn join(words: &[&Word]) -> Sentence {
    let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    Sentence {
        text: text.join(" "),
        start: words[0].start,
        end: words[words.len() - 1].end,
    }
}

/// Whisper's word times are rough, so move every cut to the quietest moment nearby.
fn cut_in_silence(mut sentences: Vec<Sentence>, samples: &[f32]) -> Vec<Sentence> {
    let total = samples.len() as f64 / MODEL_RATE as f64;
    for i in 1..sentences.len() {
        let (before, after) = (sentences[i - 1].end, sentences[i].start);
        let middle = (before + after) / 2.0;
        let cut = quietest(
            samples,
            MODEL_RATE,
            (before - 0.35)
                .max(sentences[i - 1].start + 0.2)
                .min(middle),
            (after + 0.35).min(sentences[i].end - 0.2).max(middle),
        );
        sentences[i - 1].end = cut;
        sentences[i].start = cut;
    }
    for s in &mut sentences {
        (s.start, s.end) = trim(samples, s.start, s.end.min(total));
    }
    sentences.retain(|s| s.end - s.start > 0.25);
    sentences
}

/// Drop silence at both ends but keep a short breath of it.
fn trim(samples: &[f32], start: f64, end: f64) -> (f64, f64) {
    const BREATH: f64 = 0.15;
    let frame = MODEL_RATE as usize / 50;
    let at = |s: f64| ((s * MODEL_RATE as f64) as usize).min(samples.len());
    let levels: Vec<f32> = samples[at(start)..at(end).max(at(start))]
        .chunks(frame)
        .map(level)
        .collect();
    let peak = levels.iter().copied().fold(0.0, f32::max);
    let loud = |l: &f32| *l > peak * 0.04;
    let (Some(first), Some(last)) = (levels.iter().position(loud), levels.iter().rposition(loud))
    else {
        return (start, end);
    };
    (
        (start + first as f64 / 50.0 - BREATH).max(start),
        (start + (last + 1) as f64 / 50.0 + BREATH).min(end),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| Word {
                text: w.into(),
                start: i as f64,
                end: i as f64 + 0.9,
            })
            .collect()
    }

    fn texts(text: &str) -> Vec<String> {
        to_sentences(&words(text))
            .into_iter()
            .map(|s| s.text)
            .collect()
    }

    #[test]
    fn splits_at_sentence_ends() {
        assert_eq!(
            texts("Hello there, Mr. Smith. How are you today? Fine."),
            ["Hello there, Mr. Smith.", "How are you today? Fine."]
        );
        assert_eq!(
            texts("It costs 3.5 dollars in the U. S. now."),
            ["It costs 3.5 dollars in the U. S. now."]
        );
    }

    #[test]
    fn long_sentences_break_at_a_comma() {
        let long = "one two three four five six seven eight nine ten eleven twelve thirteen \
                    fourteen, fifteen sixteen seventeen.";
        assert_eq!(texts(long).len(), 2);
    }

    #[test]
    fn cuts_land_in_silence() {
        let mut samples = vec![0.0f32; MODEL_RATE as usize * 4];
        let mut loud = |from: f64, to: f64| {
            for i in (from * 16_000.0) as usize..(to * 16_000.0) as usize {
                samples[i] = if i % 40 < 20 { 0.5 } else { -0.5 };
            }
        };
        loud(0.5, 1.8);
        loud(2.2, 3.5);
        let sentence = |start, end| Sentence {
            text: "x".into(),
            start,
            end,
        };
        // Whisper thinks the first sentence ends too early.
        let cut = cut_in_silence(vec![sentence(0.4, 1.7), sentence(1.75, 3.6)], &samples);
        assert!((1.8..2.0).contains(&cut[0].end), "{:?}", cut[0]);
        assert!((2.0..2.2).contains(&cut[1].start), "{:?}", cut[1]);
    }
}
