//! How sounds are written on the screen. Scores and the database always use the labels of
//! `lexicon`; only what people read is translated here.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use crate::{
    i18n::{self, Lang},
    lexicon::Sound,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// As in Chinese school books: British symbols, but with every r that Americans say.
    Textbook,
    /// The International Phonetic Alphabet for American English.
    Ipa,
}

impl Style {
    pub const ALL: [(Style, &str, &str); 2] = [
        (Style::Textbook, "textbook", "phonetics.textbook"),
        (Style::Ipa, "ipa", "phonetics.ipa"),
    ];
}

/// 0 when nobody has chosen, otherwise one more than the place in `Style::ALL`.
static CHOSEN: AtomicU8 = AtomicU8::new(0);

pub fn choose(key: Option<&str>) {
    let at = Style::ALL.iter().position(|s| Some(s.1) == key);
    CHOSEN.store(at.map_or(0, |i| i as u8 + 1), Relaxed);
}

/// The chosen style, or the one that people who read the interface's language learn at school.
pub fn style() -> Style {
    match CHOSEN.load(Relaxed) {
        0 if i18n::lang() == Lang::ZhCn => Style::Textbook,
        0 => Style::Ipa,
        n => Style::ALL[n as usize - 1].0,
    }
}

/// One sound as people read it.
pub fn symbol(label: &str) -> &str {
    written(label, style())
}

fn written(label: &str, style: Style) -> &str {
    if style == Style::Ipa {
        return label;
    }
    match label {
        "ɹ" => "r",
        "ɾ" => "t",
        "ɛ" => "e",
        "oʊ" => "əʊ",
        "ᵻ" => "ɪ",
        "ɐ" => "ə",
        "ɚ" => "ər",
        "ɜː" => "ɜːr",
        "ɑːɹ" => "ɑːr",
        "ɔːɹ" | "oːɹ" => "ɔːr",
        "ɪɹ" => "ɪər",
        "ɛɹ" => "eər",
        "ʊɹ" => "ʊər",
        same => same,
    }
}

/// Before which sound the stress mark of a word belongs; `None` for words of one syllable.
pub fn stress(sounds: &[Sound]) -> Option<usize> {
    let vowels = sounds.iter().filter(|s| is_vowel(&s.label)).count();
    let stressed = sounds.iter().position(|s| s.stressed)?;
    if vowels < 2 {
        return None;
    }
    // The syllable takes as many of the consonants before its vowel as a word could start with.
    let mut start = stressed;
    while start > 0 && !is_vowel(&sounds[start - 1].label) {
        let onset: Vec<&str> = sounds[start - 1..stressed]
            .iter()
            .map(|s| s.label.as_str())
            .collect();
        if !can_start(&onset) {
            break;
        }
        start -= 1;
    }
    Some(start)
}

fn is_vowel(label: &str) -> bool {
    label.starts_with([
        'ɑ', 'ɔ', 'æ', 'ə', 'ʌ', 'a', 'ɛ', 'ɚ', 'ɜ', 'e', 'ɪ', 'i', 'o', 'ʊ', 'u', 'ᵻ', 'ɐ',
    ])
}

fn can_start(onset: &[&str]) -> bool {
    match onset {
        [one] => !matches!(*one, "ŋ" | "ɾ"),
        ["s", "p" | "t" | "k" | "m" | "n" | "w" | "l"] => true,
        ["p" | "b" | "k" | "ɡ" | "f", "l"] => true,
        ["p" | "b" | "t" | "d" | "k" | "ɡ" | "f" | "θ" | "ʃ", "ɹ"] => true,
        ["t" | "d" | "k" | "ɡ" | "θ", "w"] => true,
        ["p" | "b" | "k" | "ɡ" | "f" | "v" | "m" | "h", "j"] => true,
        ["s", rest @ ..] if rest.len() == 2 => {
            matches!(rest[0], "p" | "t" | "k") && can_start(rest)
        }
        _ => false,
    }
}

/// A whole word, and the bytes of it that stand for each sound, without the stress mark.
pub fn word(labels: &[&str], stress: Option<usize>) -> (String, Vec<std::ops::Range<usize>>) {
    write(labels, stress, style())
}

fn write(
    labels: &[&str],
    stress: Option<usize>,
    style: Style,
) -> (String, Vec<std::ops::Range<usize>>) {
    let mut text = String::new();
    let mut places = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        if stress == Some(i) {
            text.push('ˈ');
        }
        let start = text.len();
        text.push_str(written(label, style));
        places.push(start..text.len());
    }
    (text, places)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexicon::Lexicon;

    fn spell(word: &str, style: Style) -> String {
        let sounds = Lexicon::bundled().word(word).swap_remove(0);
        let labels: Vec<&str> = sounds.iter().map(|s| s.label.as_str()).collect();
        write(&labels, stress(&sounds), style).0
    }

    #[test]
    fn school_books() {
        for (word, expected) in [
            ("know", "nəʊ"),
            ("red", "red"),
            ("water", "ˈwɔːtər"),
            ("very", "ˈveri"),
            ("opponents", "əˈpəʊnənts"),
            ("bird", "bɜːrd"),
            ("where", "weər"),
            ("here", "hɪər"),
            ("car", "kɑːr"),
            ("easily", "ˈiːzəli"),
        ] {
            assert_eq!(spell(word, Style::Textbook), expected);
        }
    }

    #[test]
    fn stress_goes_before_the_syllable() {
        for (word, expected) in [
            ("know", "noʊ"),
            ("mistake", "mɪˈsteɪk"),
            ("control", "kənˈtɹoʊl"),
            ("explain", "ɪkˈspleɪn"),
            ("computer", "kəmˈpjuːɾɚ"),
            ("about", "əˈbaʊt"),
            ("singer", "ˈsɪŋɚ"),
        ] {
            assert_eq!(spell(word, Style::Ipa), expected);
        }
    }

    #[test]
    fn places_leave_out_the_mark() {
        let (text, places) = write(&["ə", "p", "oʊ"], Some(1), Style::Textbook);
        assert_eq!(text, "əˈpəʊ");
        assert_eq!(&text[places[1].clone()], "p");
        assert_eq!(&text[places[2].clone()], "əʊ");
    }
}
