//! Which letters of a word spell which sound, and how to make that sound.

use std::ops::Range;

use crate::tr;

fn spellings(sound: &str) -> &'static [&'static str] {
    match sound {
        "θ" | "ð" => &["th", "the"],
        "ʃ" => &["sh", "ti", "ci", "si", "ssi", "ch", "s", "ss"],
        "ʒ" => &["si", "s", "ge", "g", "z"],
        "tʃ" => &["ch", "tch", "t"],
        "dʒ" => &["j", "g", "ge", "dg", "dge", "d"],
        "ŋ" => &["ng", "n", "ngue"],
        "k" => &["k", "c", "ck", "ch", "q", "que", "cc", "x"],
        "s" => &["s", "ss", "se", "c", "ce", "sc", "st", "x", "ps"],
        "z" => &["z", "zz", "ze", "s", "se", "ss", "x"],
        "f" => &["f", "ff", "ph", "gh", "fe"],
        "ɡ" => &["g", "gg", "gh", "gu", "x"],
        "l" => &["l", "ll", "le"],
        "ɹ" => &["r", "rr", "wr", "rh", "re"],
        "m" => &["m", "mm", "mb", "me", "mn"],
        "n" => &["n", "nn", "kn", "gn", "ne"],
        "p" => &["p", "pp", "pe"],
        "b" => &["b", "bb", "be"],
        "t" => &["t", "tt", "te", "ed", "bt", "ght"],
        "ɾ" => &["t", "tt"],
        "d" => &["d", "dd", "ed", "de"],
        "h" => &["h", "wh"],
        "v" => &["v", "ve", "f"],
        "w" => &["w", "wh", "u", "o"],
        "j" => &["y", "i", "u", "e"],
        "ɚ" | "ɜː" => &[
            "er", "ir", "ur", "or", "ar", "ear", "ere", "re", "our", "ure", "yr", "err",
        ],
        "ɑːɹ" => &["ar", "ear", "are"],
        "ɔːɹ" => &["or", "ore", "oar", "our", "oor", "ar"],
        "ɪɹ" => &["ear", "eer", "ere", "ier", "ir", "er"],
        "ɛɹ" => &["air", "are", "ear", "ere", "eir", "er", "ar"],
        "ʊɹ" => &["ure", "our", "oor", "ur"],
        _ => &[],
    }
}

fn is_vowel_letter(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w')
}

/// Bytes of `text` that spell `sounds[index]`; the whole word when no letter fits.
pub fn letters(text: &str, sounds: &[&str], index: usize) -> Range<usize> {
    let chars: Vec<(usize, char)> = text
        .char_indices()
        .flat_map(|(i, c)| c.to_lowercase().next().map(|c| (i, c)))
        .collect();
    let first = chars
        .iter()
        .position(|c| c.1.is_alphanumeric())
        .unwrap_or(0);
    let last = chars
        .iter()
        .rposition(|c| c.1.is_alphanumeric())
        .map_or(chars.len(), |i| i + 1);
    let word: Vec<char> = chars[first..last].iter().map(|c| c.1).collect();
    let byte = |i: usize| chars.get(first + i).map_or(text.len(), |c| c.0);

    // cost[s][l]: cheapest way to spell the first `s` sounds with the first `l` letters.
    let (n, m) = (sounds.len(), word.len());
    let mut cost = vec![vec![f32::INFINITY; m + 1]; n + 1];
    let mut from = vec![vec![(0usize, 0usize); m + 1]; n + 1];
    cost[0][0] = 0.0;
    for s in 0..=n {
        for l in 0..=m {
            let here = cost[s][l];
            if here.is_infinite() {
                continue;
            }
            let mut relax = |ns: usize, nl: usize, extra: f32| {
                if here + extra < cost[ns][nl] {
                    cost[ns][nl] = here + extra;
                    from[ns][nl] = (s, l);
                }
            };
            if l < m {
                let silent = if word[l] == 'e' && l + 1 == m {
                    0.4
                } else {
                    1.0
                };
                relax(s, l + 1, silent);
            }
            if s == n {
                continue;
            }
            relax(s + 1, l, 1.2);
            if l < m {
                relax(s + 1, l + 1, 3.0);
            }
            let rest = &word[l..];
            let known = spellings(sounds[s]);
            for spelling in known {
                let len = spelling.chars().count();
                if len <= rest.len() && spelling.chars().zip(rest).all(|(a, b)| a == *b) {
                    relax(s + 1, l + len, 0.0);
                }
            }
            if known.is_empty() {
                let run = rest.iter().take_while(|c| is_vowel_letter(**c)).count();
                for len in 1..=run.min(3) {
                    relax(s + 1, l + len, 0.1);
                }
            }
        }
    }

    let (mut s, mut l) = (n, m);
    while (s, l) != (0, 0) {
        let (ps, pl) = from[s][l];
        if ps == index && s == index + 1 && pl < l {
            return byte(pl)..byte(l);
        }
        (s, l) = (ps, pl);
    }
    byte(0)..byte(m)
}

/// How to say a sound, in the language of the interface.
pub fn tip(sound: &str) -> &'static str {
    let sound = match sound {
        "i" => "iː",
        "ɐ" => "ə",
        "ɔ" => "ɔː",
        "oːɹ" => "ɔːɹ",
        known if KNOWN.split(' ').any(|s| s == known) => known,
        _ => "other",
    };
    tr!(&format!("tip.{sound}"))
}

const KNOWN: &str = "θ ð ɹ l n ŋ m v f w s z ʃ ʒ tʃ dʒ p b t ɾ d k ɡ h j iː ɪ ᵻ ɛ æ ʌ ə ɑː ɔː ʊ uː \
                     eɪ aɪ ɔɪ aʊ oʊ ɜː ɚ ɑːɹ ɔːɹ ɪɹ ɛɹ ʊɹ";

#[cfg(test)]
mod tests {
    use super::*;

    fn spelt<'a>(text: &'a str, sounds: &[&str], index: usize) -> &'a str {
        &text[letters(text, sounds, index)]
    }

    #[test]
    fn finds_the_letters_of_a_sound() {
        assert_eq!(spelt("others.", &["ʌ", "ð", "ɚ", "z"], 1), "th");
        assert_eq!(spelt("others.", &["ʌ", "ð", "ɚ", "z"], 2), "er");
        assert_eq!(spelt("people", &["p", "iː", "p", "ə", "l"], 4), "le");
        assert_eq!(spelt("people", &["p", "iː", "p", "ə", "l"], 1), "eo");
        assert_eq!(spelt("knight", &["n", "aɪ", "t"], 0), "kn");
        assert_eq!(spelt("\"Think", &["θ", "ɪ", "ŋ", "k"], 0), "Th");
        assert_eq!(spelt("nation", &["n", "eɪ", "ʃ", "ə", "n"], 2), "ti");
        assert_eq!(spelt("don’t", &["d", "oʊ", "n", "t"], 3), "t");
        assert_eq!(spelt("make", &["m", "eɪ", "k"], 2), "k");
    }

    #[test]
    fn odd_input_does_not_panic() {
        assert_eq!(letters("", &["k"], 0), 0..0);
        assert_eq!(letters("é", &["eɪ"], 0), 0..2);
        assert_eq!(letters("x", &["ɛ", "k", "s"], 0), 0..1);
    }

    #[test]
    fn every_sound_has_a_tip() {
        for sound in KNOWN.split_whitespace() {
            assert_ne!(tip(sound), tip("?"), "{sound}");
        }
    }
}
