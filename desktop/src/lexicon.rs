//! Reference pronunciations from CMUdict, written in the acoustic model's phone set.

use std::collections::HashMap;

/// One sound: the label to show, and every model phone that counts as saying it correctly.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub label: String,
    pub accepted: Vec<&'static str>,
    /// A vowel with the word's main stress.
    pub stressed: bool,
}

pub struct Lexicon {
    entries: HashMap<String, Vec<Vec<String>>>,
    /// Accept ordinary American variants: reduced vowels, flapped t, merged o/a.
    lenient: bool,
}

impl Lexicon {
    /// The dictionary that ships inside the program.
    pub fn bundled() -> Self {
        Self::parse(include_str!("../assets/cmudict.dict"), true)
    }

    fn parse(text: &str, lenient: bool) -> Self {
        let mut entries: HashMap<String, Vec<Vec<String>>> = HashMap::new();
        for line in text.lines() {
            let mut fields = line.split('#').next().unwrap_or("").split_whitespace();
            let Some(head) = fields.next() else { continue };
            // Further pronunciations are written "word(2)".
            let word = head.split('(').next().unwrap_or(head);
            let phones = fields.map(str::to_owned).collect();
            entries.entry(word.to_owned()).or_default().push(phones);
        }
        Self { entries, lenient }
    }

    /// Every known pronunciation of `word`; empty when the word is unknown.
    pub fn word(&self, word: &str) -> Vec<Vec<Sound>> {
        let word = word.to_lowercase().replace('’', "'");
        self.lookup(&word)
            .iter()
            .map(|phones| to_sounds(phones, self.lenient))
            .collect()
    }

    fn lookup(&self, word: &str) -> Vec<Vec<String>> {
        if let Some(found) = self.entries.get(word) {
            return found.clone();
        }
        let Some(stem) = word.strip_suffix("'s") else {
            return Vec::new();
        };
        let mut found = self.entries.get(stem).cloned().unwrap_or_default();
        for phones in &mut found {
            let ending: &[&str] = match phones.last().map(String::as_str) {
                Some("S" | "Z" | "SH" | "ZH" | "CH" | "JH") => &["IH0", "Z"],
                Some("P" | "T" | "K" | "F" | "TH") => &["S"],
                _ => &["Z"],
            };
            phones.extend(ending.iter().map(|p| p.to_string()));
        }
        found
    }
}

fn is_vowel(phone: &str) -> bool {
    phone.ends_with(['0', '1', '2'])
}

fn to_sounds(phones: &[String], lenient: bool) -> Vec<Sound> {
    let mut sounds = Vec::new();
    let mut i = 0;
    while i < phones.len() {
        let phone = phones[i].as_str();
        let next = phones.get(i + 1).map(String::as_str);
        let after = phones.get(i + 2).map(String::as_str);
        let base = phone.trim_end_matches(['0', '1', '2']);
        let unstressed = phone.ends_with('0');
        let stressed = phone.ends_with('1');

        // The model hears vowel + r as one sound, unless the r starts the next syllable.
        if next == Some("R") && !after.is_some_and(is_vowel) {
            let merged: Option<&[&str]> = match base {
                "AA" => Some(&["ɑːɹ"]),
                "AO" | "OW" => Some(&["ɔːɹ", "oːɹ"]),
                "IH" | "IY" => Some(&["ɪɹ"]),
                "EH" => Some(&["ɛɹ"]),
                "UH" => Some(&["ʊɹ"]),
                _ => None,
            };
            if let Some(accepted) = merged {
                sounds.push(sound(accepted, lenient, stressed));
                i += 2;
                continue;
            }
        }

        let flapped = phone == "T"
            && i > 0
            && (is_vowel(&phones[i - 1]) || phones[i - 1] == "R")
            && next.is_some_and(|n| n.ends_with('0'));
        let accepted: &[&str] = match base {
            "T" if flapped => &["ɾ", "t"],
            "AA" => &["ɑː", "ɔ", "ɔː"],
            "AE" => &["æ"],
            "AH" if unstressed => &["ə", "ɐ", "ᵻ", "ɪ", "ʌ"],
            "AH" => &["ʌ"],
            "AO" => &["ɔː", "ɔ", "ɑː"],
            "AW" => &["aʊ"],
            "AY" => &["aɪ"],
            "EH" => &["ɛ"],
            "ER" if unstressed => &["ɚ"],
            "ER" => &["ɜː", "ɚ"],
            "EY" => &["eɪ"],
            "IH" if unstressed => &["ɪ", "ᵻ", "ə"],
            "IH" => &["ɪ"],
            "IY" if unstressed => &["i", "iː"],
            "IY" => &["iː", "i"],
            "OW" => &["oʊ"],
            "OY" => &["ɔɪ"],
            "UH" => &["ʊ"],
            "UW" => &["uː"],
            "B" => &["b"],
            "CH" => &["tʃ"],
            "D" => &["d"],
            "DH" => &["ð"],
            "F" => &["f"],
            "G" => &["ɡ"],
            "HH" => &["h"],
            "JH" => &["dʒ"],
            "K" => &["k"],
            "L" => &["l"],
            "M" => &["m"],
            "N" => &["n"],
            "NG" => &["ŋ"],
            "P" => &["p"],
            "R" => &["ɹ"],
            "S" => &["s"],
            "SH" => &["ʃ"],
            "T" => &["t"],
            "TH" => &["θ"],
            "V" => &["v"],
            "W" => &["w"],
            "Y" => &["j"],
            "Z" => &["z"],
            "ZH" => &["ʒ"],
            _ => &[],
        };
        if !accepted.is_empty() {
            sounds.push(sound(accepted, lenient, stressed));
        }
        i += 1;
    }
    sounds
}

fn sound(accepted: &[&'static str], lenient: bool, stressed: bool) -> Sound {
    Sound {
        label: accepted[0].to_owned(),
        accepted: accepted[..if lenient { accepted.len() } else { 1 }].to_vec(),
        stressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DICT: &str = "a AH0\na(2) EY1\nwater W AO1 T ER0\ncar K AA1 R\nvery V EH1 R IY0\n\
                        think TH IH1 NG K\nboss B AO1 S # comment\n";

    fn labels(word: &str) -> Vec<String> {
        let lexicon = Lexicon::parse(DICT, true);
        let found = lexicon.word(word);
        found
            .first()
            .map_or(vec![], |p| p.iter().map(|s| s.label.clone()).collect())
    }

    #[test]
    fn converts_to_model_phones() {
        assert_eq!(labels("Think"), ["θ", "ɪ", "ŋ", "k"]);
        assert_eq!(labels("water"), ["w", "ɔː", "ɾ", "ɚ"]);
        assert_eq!(labels("car"), ["k", "ɑːɹ"]);
        assert_eq!(labels("very"), ["v", "ɛ", "ɹ", "i"]);
    }

    #[test]
    fn possessives_and_variants() {
        assert_eq!(labels("boss's"), ["b", "ɔː", "s", "ɪ", "z"]);
        assert_eq!(labels("car’s"), ["k", "ɑːɹ", "z"]);
        assert_eq!(Lexicon::parse(DICT, true).word("a").len(), 2);
        assert!(labels("zzyzx").is_empty());
    }
}
