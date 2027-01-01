//! The language of the interface. Texts live in `assets/locales`, one file per language.

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    ZhCn,
    ZhTw,
    En,
    Ja,
    Ko,
}

/// The same languages as the web version.
pub const LANGS: [(Lang, &str, &str); 5] = [
    (Lang::ZhCn, "zh-CN", "简体中文"),
    (Lang::ZhTw, "zh-TW", "繁體中文"),
    (Lang::En, "en", "English"),
    (Lang::Ja, "ja", "日本語"),
    (Lang::Ko, "ko", "한국어"),
];

const FILES: [&str; 5] = [
    include_str!("../assets/locales/zh-CN.json"),
    include_str!("../assets/locales/zh-TW.json"),
    include_str!("../assets/locales/en.json"),
    include_str!("../assets/locales/ja.json"),
    include_str!("../assets/locales/ko.json"),
];

type Table = HashMap<String, String>;

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn table(lang: usize) -> &'static Table {
    static TABLES: [OnceLock<Table>; 5] = [const { OnceLock::new() }; 5];
    // A test makes sure that every file can be read.
    TABLES[lang].get_or_init(|| serde_json::from_str(FILES[lang]).unwrap_or_default())
}

pub fn lang() -> Lang {
    LANGS[CURRENT.load(Relaxed)].0
}

/// Such as "zh-CN".
pub fn code() -> &'static str {
    LANGS[CURRENT.load(Relaxed)].1
}

/// Use the language called `code`; anything unknown means the system's language.
pub fn set(code: Option<&str>) {
    let known = LANGS.iter().position(|l| Some(l.1) == code);
    let at = known.unwrap_or_else(|| {
        let wanted = sys_locale::get_locales().find_map(|name| matching(&name));
        LANGS.iter().position(|l| Some(l.0) == wanted).unwrap_or(2)
    });
    CURRENT.store(at, Relaxed);
}

fn matching(locale: &str) -> Option<Lang> {
    let locale = locale.replace('_', "-").to_lowercase();
    let traditional = ["hant", "-tw", "-hk", "-mo"];
    Some(match locale.split('-').next()? {
        "zh" if traditional.iter().any(|t| locale.contains(t)) => Lang::ZhTw,
        "zh" => Lang::ZhCn,
        "en" => Lang::En,
        "ja" => Lang::Ja,
        "ko" => Lang::Ko,
        _ => return None,
    })
}

pub fn text(key: &str) -> &'static str {
    let found = table(CURRENT.load(Relaxed)).get(key);
    debug_assert!(found.is_some(), "no text for {key}");
    found.map_or("", String::as_str)
}

/// Put values into a text: `{n}` is the value of `n`, `{n:day/days}` a word that depends on it.
pub fn fill(key: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut rest = text(key);
    let mut out = String::new();
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open + 1..];
        let Some(close) = rest.find('}') else { break };
        let (name, forms) = match rest[..close].split_once(':') {
            Some((name, forms)) => (name, forms.split_once('/')),
            None => (&rest[..close], None),
        };
        let value = values
            .iter()
            .find(|v| v.0 == name)
            .map_or(String::new(), |v| v.1.to_string());
        match forms {
            Some((one, _)) if value == "1" => out.push_str(one),
            Some((_, many)) => out.push_str(many),
            None => out.push_str(&value),
        }
        rest = &rest[close + 1..];
    }
    out + rest
}

/// A text in the language of the interface, with values: `tr!("lesson.count", n = 3)`.
#[macro_export]
macro_rules! tr {
    ($key:expr) => { $crate::i18n::text($key) };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill($key, &[$((stringify!($name), &$value as &dyn std::fmt::Display)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn holes(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|part| part.split('}').next()?.split(':').next())
            .collect()
    }

    #[test]
    fn every_language_says_everything() {
        let english = table(2);
        assert!(english.len() > 300);
        for (i, (_, code, _)) in LANGS.iter().enumerate() {
            let table = table(i);
            assert_eq!(table.len(), english.len(), "{code}");
            for (key, text) in english {
                let other = table.get(key).unwrap_or_else(|| panic!("{code}: {key}"));
                assert!(!other.trim().is_empty(), "{code}: {key}");
                // Units may ignore the number they stand next to.
                if !["home.times", "home.days"].contains(&key.as_str()) {
                    assert_eq!(holes(other), holes(text), "{code}: {key}");
                }
            }
        }
    }

    #[test]
    fn the_program_and_the_files_agree() {
        let mut used = BTreeSet::new();
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        for dir in [src.to_owned(), format!("{src}/ui")] {
            for file in std::fs::read_dir(dir).unwrap().flatten() {
                if file.file_name() == "i18n.rs" {
                    continue;
                }
                let Ok(code) = std::fs::read_to_string(file.path()) else {
                    continue;
                };
                let known = |word: &&str| table(2).contains_key(*word);
                used.extend(code.split('"').filter(known).map(str::to_owned));
                for part in code.replace("_str!(", "").split("tr!(").skip(1) {
                    if let Some(key) = part.trim_start().strip_prefix('"') {
                        let key = key.split('"').next().unwrap();
                        assert!(table(2).contains_key(key), "{:?}: {key}", file.path());
                    }
                }
            }
        }
        let dynamic = |k: &str| k.starts_with("tip.") || k.starts_with("level.");
        let unused: Vec<_> = table(2)
            .keys()
            .filter(|k| !dynamic(k) && !used.contains(*k))
            .collect();
        assert!(unused.is_empty(), "{unused:?}");
    }

    #[test]
    fn finds_the_language_of_a_system() {
        for (name, lang) in [
            ("zh-Hans-CN", Some(Lang::ZhCn)),
            ("zh-Hant-HK", Some(Lang::ZhTw)),
            ("zh_TW.UTF-8", Some(Lang::ZhTw)),
            ("en-GB", Some(Lang::En)),
            ("ja-JP", Some(Lang::Ja)),
            ("ko", Some(Lang::Ko)),
            ("de-DE", None),
        ] {
            assert_eq!(matching(name), lang, "{name}");
        }
    }
}
