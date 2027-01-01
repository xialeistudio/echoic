//! From a recording and its text to scores for every sound.

use std::ops::Range;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::{
    align::forced_align,
    audio::MODEL_RATE,
    lexicon::Lexicon,
    model::{LogProbs, PhonemeModel},
    spelling,
};

/// Stored with every attempt, so old scores are never compared with a different method.
pub const SCORER_VERSION: i64 = 1;
/// A word whose raw score is below this counts as not spoken.
const SPOKEN_THRESHOLD: f64 = 15.0;

/// A sound scoring below this was said wrong. Chosen on 500 sentences from speechocean762, where
/// people marked every sound: finds 83% of wrong words and wrongly flags 17% of good ones.
/// Judging by a word's average instead finds only half, as one wrong sound hides among good ones.
fn floor(sound: &str) -> f64 {
    match sound {
        // Weak vowels vary a lot between good speakers.
        "ə" | "ɚ" | "ʌ" | "ɪ" | "ᵻ" | "ɐ" => 20.0,
        _ => 25.0,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundScore {
    pub sound: String,
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordScore {
    /// The word as printed, punctuation included.
    pub text: String,
    /// `None` when the dictionary does not know the word: it is shown but not judged.
    pub score: Option<f64>,
    pub start: f64,
    pub end: f64,
    pub sounds: Vec<SoundScore>,
}

impl WordScore {
    /// The sound that went most wrong, if any did.
    pub fn weak_sound(&self) -> Option<usize> {
        let share = |i: usize| self.sounds[i].score / floor(&self.sounds[i].sound);
        // Mostly for words of one or two sounds, where the average says enough.
        let poor = self.score.is_some_and(|s| s < 40.0);
        (0..self.sounds.len())
            .filter(|&i| poor || share(i) < 1.0)
            .min_by(|&a, &b| share(a).total_cmp(&share(b)))
    }

    /// Whether one sound was said well, whatever else went wrong in the word.
    pub fn is_right(&self, index: usize) -> bool {
        let sound = &self.sounds[index];
        self.score.is_none_or(|s| s >= 40.0) && sound.score >= floor(&sound.sound)
    }

    /// Bytes of `text` that spell sound `index`.
    pub fn letters(&self, index: usize) -> Range<usize> {
        let sounds: Vec<&str> = self.sounds.iter().map(|s| s.sound.as_str()).collect();
        spelling::letters(&self.text, &sounds, index)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub accuracy: f64,
    pub fluency: f64,
    pub completeness: f64,
    pub words: Vec<WordScore>,
}

impl Report {
    /// Same weights as the web version.
    pub fn overall(&self) -> f64 {
        0.5 * self.accuracy + 0.3 * self.fluency + 0.2 * self.completeness
    }

    /// Words to practise, weakest first.
    pub fn weak_words(&self) -> Vec<usize> {
        let mut weak: Vec<usize> = (0..self.words.len())
            .filter(|&i| self.words[i].weak_sound().is_some())
            .collect();
        weak.sort_by(|&a, &b| {
            let score = |i: usize| self.words[i].score.unwrap_or(100.0);
            score(a).total_cmp(&score(b))
        });
        weak
    }
}

struct Sound {
    label: String,
    tokens: Vec<usize>,
}

pub struct Scorer {
    pub model: PhonemeModel,
    lexicon: Lexicon,
}

impl Scorer {
    pub fn new(model: PhonemeModel) -> Self {
        Self {
            model,
            lexicon: Lexicon::bundled(),
        }
    }

    /// `samples` must be at `MODEL_RATE`.
    pub fn score(&mut self, samples: &[f32], text: &str) -> Result<Report> {
        let words = split_words(text);
        let options: Vec<Vec<Vec<Sound>>> = words.iter().map(|w| self.pronunciations(w)).collect();
        let probs = self.model.log_probs(samples)?;
        let second = samples.len() as f64 / MODEL_RATE as f64 / probs.frames() as f64;
        let (choice, spans) = best_alignment(&probs, self.model.blank, &options);

        let mut spans = spans.into_iter().flatten();
        let mut scored = Vec::new();
        let mut spoken = Vec::new();
        let mut cursor = 0.0;
        for ((word, options), choice) in words.into_iter().zip(options).zip(choice) {
            let sounds = options.into_iter().nth(choice).unwrap_or_default();
            let mut raw = Vec::new();
            let mut range: Option<(f64, f64)> = None;
            let judged = !sounds.is_empty();
            let sounds: Vec<SoundScore> = sounds
                .into_iter()
                .map(|sound| {
                    let probability = match spans.next() {
                        Some(span) => {
                            let end = span.end as f64 * second;
                            range = Some((range.map_or(span.start as f64 * second, |r| r.0), end));
                            100.0 * (span.score as f64).exp().min(1.0)
                        }
                        None => 0.0,
                    };
                    raw.push(probability);
                    SoundScore {
                        sound: sound.label,
                        score: calibrate(probability),
                    }
                })
                .collect();
            let raw = mean(&raw).unwrap_or(0.0);
            let (start, end) = range.unwrap_or((cursor, cursor));
            cursor = end;
            if judged {
                spoken.push((raw >= SPOKEN_THRESHOLD).then_some((start, end)));
            }
            scored.push(WordScore {
                text: word,
                score: judged.then(|| calibrate(raw)),
                start,
                end,
                sounds,
            });
        }

        let judged: Vec<f64> = scored.iter().filter_map(|w| w.score).collect();
        let heard: Vec<(f64, f64)> = spoken.iter().flatten().copied().collect();
        Ok(Report {
            accuracy: mean(&judged).unwrap_or(0.0),
            fluency: fluency(&heard),
            completeness: 100.0 * heard.len() as f64 / spoken.len().max(1) as f64,
            words: scored,
        })
    }

    fn pronunciations(&self, word: &str) -> Vec<Vec<Sound>> {
        self.lexicon
            .word(word.trim_matches(|c: char| !c.is_alphanumeric()))
            .into_iter()
            .map(|sounds| {
                sounds
                    .into_iter()
                    .map(|s| Sound {
                        tokens: s
                            .accepted
                            .iter()
                            .filter_map(|p| self.model.token(p))
                            .collect(),
                        label: s.label,
                    })
                    .filter(|s| !s.tokens.is_empty())
                    .collect()
            })
            .collect()
    }
}

type Aligned = (Vec<crate::align::Span>, f64);

/// Pick, word by word, the pronunciation that fits the recording best.
fn best_alignment(
    probs: &LogProbs,
    blank: usize,
    options: &[Vec<Vec<Sound>>],
) -> (Vec<usize>, Option<Vec<crate::align::Span>>) {
    let mut choice = vec![0usize; options.len()];
    let run = |choice: &[usize]| {
        let sounds: Vec<&Sound> = options
            .iter()
            .zip(choice)
            .filter_map(|(o, &k)| o.get(k))
            .flatten()
            .collect();
        align(probs, blank, &sounds)
    };
    let mut best = run(&choice);
    for word in 0..options.len() {
        for k in 1..options[word].len() {
            let previous = std::mem::replace(&mut choice[word], k);
            let trial = run(&choice);
            let better = match (&trial, &best) {
                (Some(t), Some(b)) => t.1 > b.1,
                (Some(_), None) => true,
                _ => false,
            };
            if better {
                best = trial;
            } else {
                choice[word] = previous;
            }
        }
    }
    (choice, best.map(|b| b.0))
}

/// Align with one virtual class per sound, holding the summed probability of its variants.
fn align(probs: &LogProbs, blank: usize, sounds: &[&Sound]) -> Option<Aligned> {
    let mut kinds: Vec<&Vec<usize>> = Vec::new();
    // Equal neighbours must share a class so CTC still demands a blank between them.
    let targets: Vec<usize> = sounds
        .iter()
        .map(|s| {
            1 + kinds
                .iter()
                .position(|k| **k == s.tokens)
                .unwrap_or_else(|| {
                    kinds.push(&s.tokens);
                    kinds.len() - 1
                })
        })
        .collect();
    let classes = kinds.len() + 1;
    let mut table = vec![f32::NEG_INFINITY; probs.frames() * classes];
    let rows = probs.data.chunks_exact(probs.classes);
    for (row, out) in rows.zip(table.chunks_exact_mut(classes)) {
        out[0] = row[blank];
        for (slot, tokens) in out[1..].iter_mut().zip(&kinds) {
            *slot = tokens.iter().map(|&t| row[t].exp()).sum::<f32>().ln();
        }
    }
    let spans = forced_align(&table, classes, &targets, 0)?;
    // How well this path explains the audio, relative to silence.
    let gain = spans
        .iter()
        .zip(&targets)
        .flat_map(|(s, &t)| (s.start..s.end).map(move |f| (f, t)))
        .map(|(f, t)| (table[f * classes + t] - table[f * classes]) as f64)
        .sum();
    Some((spans, gain))
}

pub fn split_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for part in text.split_whitespace() {
        if part.chars().any(char::is_alphanumeric) {
            words.push(part.to_owned());
        } else if let Some(last) = words.last_mut() {
            // A lone dash belongs to the word before it.
            last.push(' ');
            last.push_str(part);
        }
    }
    words
}

/// Spread typical raw scores (30-60) over a range that reads naturally (74-88).
fn calibrate(raw: f64) -> f64 {
    100.0 * (raw.max(0.0) / 100.0).powf(0.25)
}

/// Penalise pauses over 0.25 s and speaking rates far from 2.5 words per second.
fn fluency(words: &[(f64, f64)]) -> f64 {
    let (Some(first), Some(last)) = (words.first(), words.last()) else {
        return 0.0;
    };
    if words.len() == 1 {
        return 100.0;
    }
    let pauses: Vec<f64> = words
        .windows(2)
        .map(|w| (w[1].0 - w[0].1 - 0.25).max(0.0))
        .collect();
    let gap_score = (100.0 - mean(&pauses).unwrap_or(0.0) * 120.0).max(0.0);
    let rate = words.len() as f64 / (last.1 - first.0).max(1e-6);
    let rate_score = (100.0 - (rate - 2.5).abs() / 2.5 * 50.0).max(0.0);
    (0.7 * gap_score + 0.3 * rate_score).clamp(0.0, 100.0)
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_their_punctuation() {
        assert_eq!(
            split_words("\"Don't stop,\" he said - twice."),
            ["\"Don't", "stop,\"", "he", "said -", "twice."]
        );
    }

    #[test]
    fn fluency_drops_with_pauses() {
        let smooth = fluency(&[(0.0, 0.3), (0.4, 0.7), (0.8, 1.2)]);
        let halting = fluency(&[(0.0, 0.3), (1.4, 1.7), (2.8, 3.2)]);
        assert!(smooth > 95.0 && halting < 50.0, "{smooth} {halting}");
        assert_eq!(fluency(&[]), 0.0);
    }

    #[test]
    fn calibration_matches_the_web_version() {
        assert_eq!(calibrate(0.0), 0.0);
        assert!((calibrate(50.0) - 84.0896).abs() < 1e-3);
    }

    #[test]
    fn one_wrong_sound_is_not_hidden_by_good_ones() {
        let sound = |sound: &str, score| SoundScore {
            sound: sound.into(),
            score,
        };
        // "aids" said for "ages", as the model scored it.
        let word = WordScore {
            text: "ages.".into(),
            score: Some(82.0),
            start: 0.0,
            end: 0.0,
            sounds: vec![
                sound("eɪ", 99.0),
                sound("dʒ", 22.0),
                sound("ə", 23.0),
                sound("z", 96.0),
            ],
        };
        assert_eq!(word.weak_sound(), Some(1));
        assert_eq!(&word.text[word.letters(1)], "g");
    }

    #[test]
    fn weakest_words_come_first() {
        let word = |score: Option<f64>| WordScore {
            text: "x".into(),
            score,
            start: 0.0,
            end: 0.0,
            sounds: vec![SoundScore {
                sound: "k".into(),
                score: score.unwrap_or(0.0),
            }],
        };
        let report = Report {
            accuracy: 0.0,
            fluency: 0.0,
            completeness: 0.0,
            words: vec![word(Some(21.0)), word(Some(90.0)), word(Some(5.0))],
        };
        assert_eq!(report.weak_words(), [2, 0]);
    }
}
