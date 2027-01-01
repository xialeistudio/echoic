//! Practising one sound: which sentences to read, and when to come back to it.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::{
    lexicon::Lexicon,
    score::{Report, split_words},
    spelling,
    store::Lesson,
};

/// Sentences in one set.
const SET: usize = 10;
/// Days until the next review after so many good sets in a row.
const REST: [u64; 6] = [1, 3, 7, 14, 30, 60];
/// How much of a set has to be right for the review to move further away.
const GOOD: f64 = 0.8;

/// The new stage and the days to wait. A poor set starts again tomorrow.
pub fn next_review(stage: usize, right: usize, total: usize) -> (usize, u64) {
    if total == 0 || (right as f64) < GOOD * total as f64 {
        return (0, REST[0]);
    }
    (stage + 1, REST[stage.min(REST.len() - 1)])
}

/// How often `sound` was said, and how often it was right.
pub fn tally(report: &Report, sound: &str) -> (usize, usize) {
    let said = report
        .words
        .iter()
        .flat_map(|word| (0..word.sounds.len()).map(move |i| (word, i)))
        .filter(|(word, i)| word.sounds[*i].sound == sound);
    said.fold((0, 0), |(right, total), (word, i)| {
        (right + usize::from(word.is_right(i)), total + 1)
    })
}

/// Bytes of `word` that spell `sound`, if the word has it.
pub fn letters(lexicon: &Lexicon, word: &str, sound: &str) -> Option<std::ops::Range<usize>> {
    let plain = word.trim_matches(|c: char| !c.is_alphanumeric());
    let sounds = lexicon.word(plain).into_iter().next()?;
    let labels: Vec<&str> = sounds.iter().map(|s| s.label.as_str()).collect();
    let at = labels.iter().position(|l| *l == sound)?;
    Some(spelling::letters(word, &labels, at))
}

/// A set of sentences with `sound`, as lesson and place. Those it went wrong in come first, then
/// ones of a comfortable length. `day` varies the choice from one day to the next.
pub fn choose(
    lessons: &[Lesson],
    lexicon: &Lexicon,
    sound: &str,
    missed: &[(i64, usize)],
    day: u64,
) -> Vec<(i64, usize)> {
    let mut found = Vec::new();
    for lesson in lessons {
        for (i, sentence) in lesson.sentences.iter().flatten().enumerate() {
            let words = split_words(&sentence.text);
            let hits = words
                .iter()
                .filter(|w| letters(lexicon, w, sound).is_some())
                .count();
            if hits == 0 {
                continue;
            }
            let place = (lesson.id, i);
            let mut hash = DefaultHasher::new();
            (day, place).hash(&mut hash);
            let rank = (
                !missed.contains(&place),
                !(4..=14).contains(&words.len()),
                std::cmp::Reverse(hits.min(2)),
                hash.finish(),
            );
            found.push((rank, place));
        }
    }
    found.sort();
    found.truncate(SET);
    found.into_iter().map(|(_, place)| place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        asr::Sentence,
        score::{SoundScore, WordScore},
    };

    #[test]
    fn reviews_move_apart_while_it_goes_well() {
        let mut stage = 0;
        let mut waits = Vec::new();
        for _ in 0..7 {
            let (next, days) = next_review(stage, 9, 10);
            waits.push(days);
            stage = next;
        }
        assert_eq!(waits, [1, 3, 7, 14, 30, 60, 60]);
        assert_eq!(next_review(stage, 7, 10), (0, 1));
        assert_eq!(next_review(3, 0, 0), (0, 1));
    }

    #[test]
    fn picks_sentences_with_the_sound() {
        let lesson = |id, texts: &[&str]| Lesson {
            id,
            title: String::new(),
            origin: String::new(),
            audio: String::new(),
            duration: 0.,
            size: 0,
            sentences: Some(
                texts
                    .iter()
                    .map(|t| Sentence {
                        text: (*t).into(),
                        start: 0.,
                        end: 1.,
                    })
                    .collect(),
            ),
            position: 0,
            practised: 0,
            score: None,
            url: None,
        };
        let lessons = [
            lesson(
                1,
                &[
                    "Playing cards is fun.",
                    "I think so.",
                    "I think that three is enough.",
                ],
            ),
            lesson(2, &["Thank you.", "Both of them went north today."]),
        ];
        let lexicon = Lexicon::bundled();
        let set = choose(&lessons, &lexicon, "θ", &[(2, 0)], 1);
        assert_eq!(set.len(), 4);
        assert_eq!(set[0], (2, 0));
        assert!(!set.contains(&(1, 0)));
        // Short scraps come last.
        assert_eq!(set[3], (1, 1));
        let range = letters(&lexicon, "“North,", "θ").unwrap();
        assert_eq!(&"“North,"[range], "th");
    }

    #[test]
    fn counts_every_time_a_sound_was_said() {
        let word = |sounds: &[(&str, f64)]| WordScore {
            text: "x".into(),
            score: Some(80.),
            start: 0.,
            end: 0.,
            sounds: sounds
                .iter()
                .map(|(sound, score)| SoundScore {
                    sound: (*sound).into(),
                    score: *score,
                })
                .collect(),
        };
        let report = Report {
            accuracy: 0.,
            fluency: 0.,
            completeness: 0.,
            words: vec![word(&[("θ", 90.), ("ɪ", 80.)]), word(&[("θ", 5.)])],
        };
        assert_eq!(tally(&report, "θ"), (1, 2));
        assert_eq!(tally(&report, "z"), (0, 0));
    }
}
