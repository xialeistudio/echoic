//! Colours, type and the few controls every page shares.

use std::f32::consts::TAU;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Hsla, PathBuilder, Pixels,
    SharedString, Stateful, Window, canvas, div, point, prelude::*, px, rgb,
};
use gpui_component::tooltip::Tooltip;

use crate::tr;

pub use super::look::{ease, reading_font, t};

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Charis SIL has every phonetic symbol; Charter does not.
pub const PHONETIC: &str = "Charis SIL";

pub const REGULAR: FontWeight = FontWeight::NORMAL;
/// Charter has no semibold, so everything emphasised uses its bold.
pub const BOLD: FontWeight = FontWeight::BOLD;

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Play,
    Stop,
    Microphone,
    Headphones,
    PreviousTrack,
    NextTrack,
    Loop,
    Back,
    Check,
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Points along a circle, from and to in turns, clockwise from the right.
fn arc(x: f32, y: f32, radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let steps = ((to - from).abs() * 48.).ceil().max(1.) as usize;
    (0..=steps)
        .map(|i| {
            let turn = TAU * (from + (to - from) * i as f32 / steps as f32);
            (x + radius * turn.cos(), y + radius * turn.sin())
        })
        .collect()
}

fn square(x: f32, y: f32, side: f32) -> Vec<(f32, f32)> {
    // One step past the start, so that the first corner is joined like the others.
    vec![
        (x, y),
        (x + side, y),
        (x + side, y + side),
        (x, y + side),
        (x, y),
        (x + 1., y),
    ]
}

/// Icons on a 24-unit grid, drawn here so they stay sharp at any size.
pub fn glyph(kind: Glyph, size: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let unit = size / 24.0;
            let at = |x: f32, y: f32| bounds.origin + point(px(x * unit), px(y * unit));
            let mut lines: Vec<Vec<(f32, f32)>> = Vec::new();
            let block = |window: &mut Window, x: f32, y: f32, w: f32, h: f32, radius: f32| {
                let area = gpui::Bounds::new(at(x, y), gpui::size(px(w * unit), px(h * unit)));
                window.paint_quad(gpui::fill(area, color).corner_radii(px(radius * unit)));
            };
            match kind {
                Glyph::Play | Glyph::PreviousTrack | Glyph::NextTrack => {
                    let shape = match kind {
                        Glyph::Play => [(7.5, 4.), (20.5, 12.), (7.5, 20.)],
                        Glyph::NextTrack => [(5., 5.), (16., 12.), (5., 19.)],
                        _ => [(19., 5.), (8., 12.), (19., 19.)],
                    };
                    let mut path = PathBuilder::fill();
                    path.add_polygon(&shape.map(|(x, y)| at(x, y)), true);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                    match kind {
                        Glyph::NextTrack => block(window, 17.5, 5., 2.2, 14., 1.),
                        Glyph::PreviousTrack => block(window, 4.3, 5., 2.2, 14., 1.),
                        _ => {}
                    }
                }
                Glyph::Stop => block(window, 5.5, 5.5, 13., 13., 2.),
                Glyph::Microphone => {
                    block(window, 8.5, 2.5, 7., 12., 3.5);
                    lines.extend([
                        arc(12., 11., 6.8, 0., 0.5),
                        vec![(12., 17.8), (12., 21.5)],
                        vec![(8.5, 21.5), (15.5, 21.5)],
                    ]);
                }
                Glyph::Headphones => {
                    lines.push(arc(12., 12.5, 8.5, 0.5, 1.));
                    block(window, 2.5, 12.5, 4.6, 8., 2.);
                    block(window, 16.9, 12.5, 4.6, 8., 2.);
                }
                Glyph::Loop => lines.extend([
                    vec![(17., 3.), (20., 6.), (17., 9.)],
                    vec![(20., 6.), (8., 6.), (5.2, 7.2), (4., 10.), (4., 12.)],
                    vec![(7., 21.), (4., 18.), (7., 15.)],
                    vec![(4., 18.), (16., 18.), (18.8, 16.8), (20., 14.), (20., 12.)],
                ]),
                Glyph::Back => lines.push(vec![(14.5, 5.5), (8., 12.), (14.5, 18.5)]),
                Glyph::Minimize => lines.push(vec![(2., 12.), (22., 12.)]),
                Glyph::Maximize => lines.push(square(2., 2., 20.)),
                Glyph::Restore => {
                    lines.push(square(2., 7., 15.));
                    lines.push(vec![(7., 7.), (7., 2.), (22., 2.), (22., 17.), (17., 17.)]);
                }
                Glyph::Close => {
                    lines.push(vec![(2., 2.), (22., 22.)]);
                    lines.push(vec![(22., 2.), (2., 22.)]);
                }
                Glyph::Check => lines.push(vec![(5., 12.5), (10., 17.5), (19.5, 7.)]),
            }
            for line in lines {
                let mut path = PathBuilder::stroke(px(2. * unit));
                path.move_to(at(line[0].0, line[0].1));
                for (x, y) in &line[1..] {
                    path.line_to(at(*x, *y));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
}

pub type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What is drawn around a round button.
#[derive(Clone, Copy, PartialEq)]
pub enum Halo {
    None,
    /// How much has been played, 0 to 1.
    Progress(f32),
    /// Loudness of the microphone, 0 to 1.
    Voice(f32),
    /// Part of a circle going round; the position in turns.
    Working(f32),
}

/// One round button of the player.
pub struct Control {
    pub id: &'static str,
    pub label: SharedString,
    pub shortcut: &'static str,
    pub face: AnyElement,
    /// Diameter.
    pub size: f32,
    /// The one main button.
    pub main: bool,
    pub on: bool,
    pub enabled: bool,
    pub halo: Halo,
    pub press: Click,
}

/// Room every button gets, so halos do not move their neighbours.
const DECK: f32 = 92.;

impl IntoElement for Control {
    type Element = Div;

    fn into_element(self) -> Div {
        let p = t();
        let (size, halo, main) = (self.size, self.halo, self.main);
        let press = self.press;
        let tip = SharedString::from(tr!("control.tip", label = self.label, key = self.shortcut));
        let (fill, hovered, pressed) = match (main, self.on) {
            (true, _) => (rgb(p.accent), rgb(p.fill_hover), rgb(p.fill_press)),
            (false, true) => (rgb(p.accent_soft), rgb(p.accent_soft), rgb(p.press)),
            (false, false) => (rgb(p.button), rgb(p.hover), rgb(p.press)),
        };
        let ring = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let centre = bounds.center();
                let mut stroke = |radius: f32, from: f32, to: f32| {
                    let mut path = PathBuilder::stroke(px(3.));
                    let points = arc(0., 0., radius, from, to);
                    let at = |(x, y): (f32, f32)| centre + point(px(x), px(y));
                    path.move_to(at(points[0]));
                    for p in &points[1..] {
                        path.line_to(at(*p));
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, c(t().accent));
                    }
                };
                match halo {
                    Halo::None => {}
                    Halo::Progress(k) => stroke(size / 2. + 4., -0.25, -0.25 + k.max(0.005)),
                    Halo::Working(turn) => stroke(size / 2. + 5., turn, turn + 0.28),
                    Halo::Voice(level) => {
                        for (reach, strength) in [(6. + 10. * level, 0.16), (2. + 6. * level, 0.28)]
                        {
                            let r = size / 2. + reach;
                            let area = gpui::Bounds::centered_at(
                                centre,
                                gpui::size(px(2. * r), px(2. * r)),
                            );
                            window.paint_quad(
                                gpui::fill(area, c(t().accent).opacity(strength))
                                    .corner_radii(px(r)),
                            );
                        }
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let button = div()
            .id(self.id)
            .role(gpui::Role::Button)
            .aria_label(self.label.clone())
            .tab_index(0)
            .size(px(size))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(fill)
            .when(!main, |s| {
                s.border_1()
                    .border_color(rgb(if self.on { p.accent } else { p.rim }))
            })
            .when(!self.enabled, |s| s.opacity(0.4))
            .when(self.enabled, |s| {
                s.cursor_pointer()
                    .hover(move |s| s.bg(hovered))
                    .active(move |s| s.bg(pressed))
                    .on_click(move |e, window, cx| press(e, window, cx))
            })
            .focus_visible(|s| s.border_2().border_color(c(t().ink)))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(self.face);
        div()
            .w(px(size.max(56.) + 12.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .relative()
                    .h(px(DECK))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ring)
                    .child(button),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .whitespace_nowrap()
                    .text_color(rgb(if self.on { p.accent_ink } else { p.mute }))
                    .when(main, |s| s.font_weight(BOLD).text_color(rgb(p.accent_ink)))
                    .child(self.label),
            )
    }
}

/// Fill, edge, text, hovered fill and pressed fill of a button.
type Paint = [u32; 5];

fn plain() -> Paint {
    [t().button, t().edge, t().ink, t().hover, t().press]
}

fn strong() -> Paint {
    [
        t().fill,
        t().fill,
        t().on_accent,
        t().fill_hover,
        t().fill_press,
    ]
}

fn chosen() -> Paint {
    [
        t().accent_soft,
        t().accent,
        t().accent_ink,
        t().accent_soft,
        t().accent_soft,
    ]
}

fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    [fill, edge, text, hovered, pressed]: Paint,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .flex_none()
        .h(px(36.))
        .px(px(16.))
        .rounded_full()
        .flex()
        .items_center()
        .text_size(px(14.))
        .font_weight(BOLD)
        .bg(rgb(fill))
        .border_1()
        .border_color(rgb(edge))
        .text_color(rgb(text))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hovered)))
        .active(move |s| s.bg(rgb(pressed)))
        .focus_visible(|s| s.border_color(c(t().accent)))
        .on_click(press)
        .child(label)
}

/// A small secondary button.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    pill(id, label, plain(), press)
}

/// The one thing to do next on a page.
pub fn primary(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    pill(id, label, strong(), press)
}

/// A choice that is either on or off, such as a filter.
pub fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    pill(id, label, if on { chosen() } else { plain() }, press)
        .h(px(32.))
        .px(px(14.))
        .when(!on, |s| s.font_weight(REGULAR))
}

pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(21.))
        .line_height(px(28.))
        .font_weight(BOLD)
        .child(text.into())
}

pub fn note(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(rgb(t().mute))
        .child(text.into())
}

pub fn meter(fraction: f32, color: u32) -> Div {
    div()
        .h(px(3.))
        .w_full()
        .rounded_full()
        .bg(rgb(t().line))
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(rgb(color))
                .w(gpui::relative(fraction.clamp(0., 1.))),
        )
}

/// Length above size, in a column of its own.
pub fn length_and_size(seconds: f64, bytes: u64) -> Div {
    let known = |yes: bool, text: String| if yes { text } else { "–".into() };
    div()
        .w(px(72.))
        .flex_none()
        .text_right()
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(22.))
                .child(known(seconds > 0., minutes(seconds))),
        )
        .child(note(known(bytes > 0, megabytes(bytes))).text_size(px(13.)))
}

pub fn minutes(seconds: f64) -> String {
    let s = seconds.round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn megabytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 10_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", bytes.div_ceil(1000))
    }
}

/// Vertical bars around a centre line. Each is (x, height 0..1, colour).
pub fn waveform(bars: Vec<(f32, f32, u32)>, height: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (x, level, color) in &bars {
                let h = (level * height).max(3.0);
                let origin = bounds.origin + point(px(*x), px((height - h) / 2.0));
                window.paint_quad(
                    gpui::fill(
                        gpui::Bounds::new(origin, gpui::size(px(3.), px(h))),
                        rgb(*color),
                    )
                    .corner_radii(px(1.5)),
                );
            }
        },
    )
    .w_full()
    .h(px(height))
}

/// Accuracy at the top, fluency left, completeness right. The centre means 50.
/// `grown` runs from 0 to 1 while a fresh result opens up.
pub fn radar(scores: [f64; 3], grown: f32) -> Div {
    const AXES: [(f32, f32); 3] = [(0., -1.), (-0.866, 0.5), (0.866, 0.5)];
    const CENTRE: (f32, f32) = (110., 89.);
    const RADIUS: f32 = 61.;
    let web = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |i: usize, k: f32| {
                bounds.origin
                    + point(
                        px(CENTRE.0 + AXES[i].0 * RADIUS * k),
                        px(CENTRE.1 + AXES[i].1 * RADIUS * k),
                    )
            };
            let shape = |k: [f32; 3]| [at(0, k[0]), at(1, k[1]), at(2, k[2])];
            let mut draw = |points: &[gpui::Point<Pixels>], width: Option<f32>, color: Hsla| {
                let mut path = match width {
                    Some(w) => PathBuilder::stroke(px(w)),
                    None => PathBuilder::fill(),
                };
                path.add_polygon(points, points.len() > 2);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            draw(&shape([1.; 3]), None, c(t().hover));
            draw(&shape([1.; 3]), Some(1.), c(t().edge));
            draw(&shape([0.5; 3]), Some(1.), c(t().line));
            for i in 0..3 {
                draw(&[at(i, 0.), at(i, 1.)], Some(1.), c(t().line));
            }
            let k = scores.map(|s| ((s - 50.) / 50.).clamp(0.03, 1.) as f32 * grown);
            draw(&shape(k), None, c(t().accent).opacity(0.22));
            draw(&shape(k), Some(2.25), c(t().accent));
            for (i, k) in k.into_iter().enumerate() {
                let dot = |r: f32, color: u32| {
                    gpui::fill(
                        gpui::Bounds::centered_at(at(i, k), gpui::size(px(2. * r), px(2. * r))),
                        rgb(color),
                    )
                    .corner_radii(px(r))
                };
                window.paint_quad(dot(4.5, t().screen));
                window.paint_quad(dot(3.2, t().accent));
            }
        },
    )
    .absolute()
    .size_full();
    let label = |name: &'static str, score: f64, x: f32, y: f32| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(100.))
            .flex()
            .justify_center()
            .items_baseline()
            .gap(px(5.))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(t().mute))
                    .child(name),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(24.))
                    .font_weight(BOLD)
                    .child(format!("{:.0}", score * grown as f64)),
            )
    };
    div()
        .relative()
        .flex_none()
        .w(px(220.))
        .h(px(164.))
        .child(web)
        .child(label(tr!("score.accuracy"), scores[0], 60., 0.))
        .child(label(tr!("score.fluency"), scores[1], 0., 128.))
        .child(label(tr!("score.completeness"), scores[2], 125., 128.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_lengths_read_well() {
        assert_eq!(megabytes(448_000), "448 KB");
        assert_eq!(megabytes(5_082_000), "5.1 MB");
        assert_eq!(megabytes(317_712_780), "318 MB");
        assert_eq!(minutes(318.4), "5:18");
        assert_eq!(minutes(3661.), "1:01:01");
    }
}
