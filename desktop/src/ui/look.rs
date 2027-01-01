//! Colours, fonts and motion the user can choose. They change rarely and are read everywhere.

use std::{
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Instant,
};

use gpui::{App, Font, FontFallbacks, FontWeight, SharedString, WindowAppearance, px, rgb};
use gpui_component::{Theme, ThemeMode};

use crate::i18n::{self, Lang};

pub struct Palette {
    /// Behind everything.
    pub body: u32,
    pub hover_body: u32,
    /// The panel pages sit on.
    pub screen: u32,
    pub rim: u32,
    pub hover: u32,
    pub ink: u32,
    pub mute: u32,
    /// Words that have not been played yet.
    pub faded: u32,
    pub line: u32,
    pub idle: u32,
    pub edge: u32,
    pub button: u32,
    pub press: u32,
    /// Orange for shapes: the original recording, progress, the record button.
    pub accent: u32,
    /// Orange dark or light enough to read as text.
    pub accent_ink: u32,
    pub accent_soft: u32,
    pub fill: u32,
    pub fill_hover: u32,
    pub fill_press: u32,
    pub on_accent: u32,
    /// The learner's recording.
    pub mine: u32,
    /// Sounds to practise, and things that failed.
    pub wrong: u32,
    pub wrong_bar: u32,
    pub wrong_soft: u32,
    /// No practice, then little to much.
    pub heat: [u32; 5],
}

static LIGHT: Palette = Palette {
    body: 0xf0f0f2,
    hover_body: 0xe2e2e6,
    screen: 0xffffff,
    rim: 0xe0e0e4,
    hover: 0xf4f3f5,
    ink: 0x1d1c1f,
    mute: 0x66646b,
    faded: 0x8c8a92,
    line: 0xe5e4e8,
    idle: 0xd6d5da,
    edge: 0xcfced4,
    button: 0xffffff,
    press: 0xeae9ed,
    accent: 0xf26a1b,
    accent_ink: 0xb84600,
    accent_soft: 0xfff0e6,
    fill: 0xcc4b00,
    fill_hover: 0xb94400,
    fill_press: 0xa63d00,
    on_accent: 0xffffff,
    mine: 0x4b4a55,
    wrong: 0xc8102e,
    wrong_bar: 0xe5384f,
    wrong_soft: 0xfdecef,
    heat: [0xe9e8ec, 0xffd9bf, 0xffaf7a, 0xf47a2c, 0xb84600],
};

static DARK: Palette = Palette {
    body: 0x17161a,
    hover_body: 0x2b2930,
    screen: 0x211f24,
    rim: 0x322f36,
    hover: 0x2b2830,
    ink: 0xf0eef2,
    mute: 0xa5a1ab,
    faded: 0x7f7b86,
    line: 0x34313a,
    idle: 0x4a4650,
    edge: 0x4c4853,
    button: 0x2a272e,
    press: 0x37333c,
    accent: 0xff8533,
    accent_ink: 0xff9d5c,
    accent_soft: 0x3b2617,
    fill: 0xff8533,
    fill_hover: 0xff9650,
    fill_press: 0xe8762a,
    on_accent: 0x1d1003,
    mine: 0xc9c5d2,
    wrong: 0xff7a8a,
    wrong_bar: 0xff5d73,
    wrong_soft: 0x40212a,
    heat: [0x2d2a32, 0x5a3115, 0x96480f, 0xdc6a1c, 0xffab73],
};

static IS_DARK: AtomicBool = AtomicBool::new(false);
static STILL: AtomicBool = AtomicBool::new(false);
/// English first, then the font for Chinese, Japanese or Korean. Empty means the default.
static FONTS: RwLock<[SharedString; 2]> =
    RwLock::new([SharedString::new_static(""), SharedString::new_static("")]);

/// The colours in use.
pub fn t() -> &'static Palette {
    if IS_DARK.load(Relaxed) { &DARK } else { &LIGHT }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [(Self, &'static str, &'static str); 3] = [
        (Self::System, "system", "settings.system"),
        (Self::Light, "light", "settings.light"),
        (Self::Dark, "dark", "settings.dark"),
    ];

    pub fn from_key(key: Option<&str>) -> Self {
        Self::ALL
            .into_iter()
            .find(|a| Some(a.1) == key)
            .map_or(Self::System, |a| a.0)
    }
}

/// Switch every colour, including those of the input fields and menus.
pub fn apply(appearance: Appearance, system: WindowAppearance, cx: &mut App) {
    let dark = match appearance {
        Appearance::Light => false,
        Appearance::Dark => true,
        Appearance::System => matches!(
            system,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    IS_DARK.store(dark, Relaxed);
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    let p = t();
    let color = |hex: u32| rgb(hex).into();
    Theme::update(cx, |theme| {
        theme.font_family = english_family();
        theme.radius = px(8.);
        let c = &mut theme.colors;
        c.background = color(p.screen);
        c.foreground = color(p.ink);
        c.muted_foreground = color(p.mute);
        c.border = color(p.line);
        c.input = color(p.edge);
        c.ring = color(p.accent);
        c.caret = color(p.accent);
        c.primary = color(p.fill);
        c.primary_foreground = color(p.on_accent);
        c.popover = color(p.screen);
        c.popover_foreground = color(p.ink);
        c.accent = color(p.hover);
        c.accent_foreground = color(p.ink);
        c.list = color(p.screen);
        c.list_hover = color(p.hover);
        c.list_active = color(p.accent_soft);
        c.list_active_border = color(p.accent);
        let mut selection: gpui::Hsla = color(p.accent);
        selection.a = 0.3;
        c.selection = selection;
    });
}

pub const DEFAULT_ENGLISH: &str = if cfg!(target_os = "macos") {
    "Charter"
} else {
    // Charter's descendant, which comes with the app.
    "Charis SIL"
};

/// What comes with the system, for the language of the interface.
pub fn default_cjk() -> &'static str {
    let [mac, windows, other] = match i18n::lang() {
        Lang::ZhCn | Lang::En => ["PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC"],
        Lang::ZhTw => ["PingFang TC", "Microsoft JhengHei", "Noto Sans CJK TC"],
        Lang::Ja => ["Hiragino Sans", "Yu Gothic", "Noto Sans CJK JP"],
        Lang::Ko => ["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR"],
    };
    if cfg!(target_os = "macos") {
        mac
    } else if cfg!(windows) {
        windows
    } else {
        other
    }
}

/// Where the choice of font is remembered; every script has its own.
pub fn cjk_setting() -> &'static str {
    match i18n::lang() {
        Lang::ZhCn | Lang::En => "chinese_font",
        Lang::ZhTw => "traditional_chinese_font",
        Lang::Ja => "japanese_font",
        Lang::Ko => "korean_font",
    }
}

pub fn set_fonts(english: &str, cjk: &str) {
    *FONTS.write().unwrap_or_else(|e| e.into_inner()) =
        [english.to_owned().into(), cjk.to_owned().into()];
}

fn family(which: usize, default: &'static str) -> SharedString {
    let chosen = FONTS.read().unwrap_or_else(|e| e.into_inner())[which].clone();
    if chosen.is_empty() {
        default.into()
    } else {
        chosen
    }
}

pub fn english_family() -> SharedString {
    family(0, DEFAULT_ENGLISH)
}

pub fn cjk_family() -> SharedString {
    family(1, default_cjk())
}

/// English in the chosen English font; what it lacks comes from the other one.
pub fn reading_font(weight: FontWeight) -> Font {
    Font {
        family: english_family(),
        features: Default::default(),
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            cjk_family().to_string(),
            "Charis SIL".into(),
            default_cjk().into(),
            // Titles and names may be in another language than the interface.
            "PingFang SC".into(),
            "Microsoft YaHei".into(),
        ])),
        weight,
        style: Default::default(),
    }
}

/// Font families of this computer: those for English text, and those for the interface's script.
/// Opens every font once, so call it in the background.
pub fn installed_fonts(text: &gpui::TextSystem) -> [Vec<SharedString>; 2] {
    let sample = match i18n::lang() {
        Lang::ZhCn | Lang::En => "这们，",
        Lang::ZhTw => "這們，",
        Lang::Ja => "あ漢ン",
        Lang::Ko => "한글",
    };
    let mut lists = [Vec::new(), Vec::new()];
    for name in text.all_font_names() {
        // A leading dot marks the system's private fonts.
        if name.starts_with('.') || name.starts_with('@') {
            continue;
        }
        let font = gpui::font(name.clone());
        let id = text.resolve_font(&font);
        // A family that cannot be opened resolves to some other font.
        if text
            .get_font_for_id(id)
            .is_none_or(|f| f.family != font.family)
        {
            continue;
        }
        let has = |sample: &str| sample.chars().all(|c| text.advance(id, px(16.), c).is_ok());
        if has(sample) {
            lists[1].push(name.into());
        } else if has("aegQ?’") {
            lists[0].push(name.into());
        }
    }
    lists
}

/// Follow the system's "reduce motion" switch.
pub fn read_motion(cx: &mut App) {
    #[cfg(target_os = "macos")]
    let still =
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    #[cfg(not(target_os = "macos"))]
    let still = false;
    STILL.store(still, Relaxed);
    cx.set_reduce_motion(still);
}

/// How far a movement has come, 0 to 1, fast at first. Times in seconds.
pub fn ease(since: Instant, delay: f32, length: f32) -> f32 {
    if STILL.load(Relaxed) {
        return 1.;
    }
    let k = ((since.elapsed().as_secs_f32() - delay) / length).clamp(0., 1.);
    1. - (1. - k).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast between two colours.
    fn contrast(a: u32, b: u32) -> f64 {
        let light = |hex: u32| {
            let part = |shift: u32| {
                let v = f64::from(hex >> shift & 255) / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_is_readable_in_both_modes() {
        for p in [&LIGHT, &DARK] {
            for (text, ground) in [
                (p.ink, p.screen),
                (p.ink, p.body),
                (p.mute, p.screen),
                (p.mute, p.body),
                (p.accent_ink, p.screen),
                (p.accent_ink, p.accent_soft),
                (p.on_accent, p.fill),
                (p.on_accent, p.fill_hover),
                (p.wrong, p.screen),
                (p.wrong, p.wrong_soft),
            ] {
                let c = contrast(text, ground);
                assert!(c >= 4.5, "{text:06x} on {ground:06x}: {c:.2}");
            }
            // Shapes need less.
            for shape in [p.accent, p.mine, p.wrong_bar] {
                assert!(contrast(shape, p.screen) >= 3., "{shape:06x}");
            }
        }
    }

    #[test]
    fn appearance_keys() {
        assert_eq!(Appearance::from_key(None), Appearance::System);
        assert_eq!(Appearance::from_key(Some("dark")), Appearance::Dark);
    }
}
