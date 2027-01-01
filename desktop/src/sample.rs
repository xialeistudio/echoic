//! A short lesson that comes with the app, so there is something to practise straight away.
//! From "Words and Their Stories" by VOA Learning English, which is in the public domain.

use std::fs;

use anyhow::Result;

use crate::{asr::Sentence, audio, store::Store};

const SOUND: &[u8] = include_bytes!("../assets/sample/playing-cards.mp3");
/// Stands where other lessons have their web address.
const MARK: &str = "echoic:sample";

const SENTENCES: [(&str, f64, f64); 6] = [
    (
        "Playing cards is a popular pastime for people of all ages.",
        0.4,
        6.01,
    ),
    (
        "Some games are easy, while others are complex.",
        7.27,
        11.54,
    ),
    ("And people of all walks of life play cards.", 12.4, 16.19),
    ("A set of playing cards is called a deck.", 17.25, 20.78),
    (
        "A deck of cards is not costly, and can be bought almost anywhere.",
        21.68,
        27.78,
    ),
    (
        "With one deck of 52 cards, you can play many different games.",
        28.81,
        34.19,
    ),
];

/// The sample's lesson, added first if it is not there.
pub fn install(store: &Store) -> Result<i64> {
    if let Some(lesson) = store.lesson_from(MARK)? {
        return Ok(lesson);
    }
    let packed = store.path("lessons/sample.download");
    let name = format!(
        "lessons/sample-{}.wav",
        chrono::Local::now().timestamp_micros()
    );
    fs::write(&packed, SOUND)?;
    let seconds = audio::import(&packed, &store.path(&name));
    let _ = fs::remove_file(&packed);
    let lesson = store.add_lesson(
        "Playing Cards",
        "VOA Words and Their Stories",
        Some(MARK),
        &name,
        seconds?,
    )?;
    store.set_sentences(
        lesson,
        &SENTENCES.map(|(text, start, end)| Sentence {
            text: text.into(),
            start,
            end,
        }),
    )?;
    Ok(lesson)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_can_be_added_once() {
        let dir = std::env::temp_dir().join(format!("echoic-sample-{}", std::process::id()));
        let store = Store::open(&dir).unwrap();
        let id = install(&store).unwrap();
        assert_eq!(install(&store).unwrap(), id);
        let lessons = store.lessons().unwrap();
        assert_eq!(lessons.len(), 1);
        let sentences = lessons[0].sentences.as_ref().unwrap();
        assert!(sentences.last().unwrap().end < lessons[0].duration);
        let lexicon = crate::lexicon::Lexicon::bundled();
        for word in sentences.iter().flat_map(|s| s.text.split_whitespace()) {
            let plain = word.trim_matches(|c: char| !c.is_alphanumeric());
            assert!(plain == "52" || !lexicon.word(plain).is_empty(), "{word}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
