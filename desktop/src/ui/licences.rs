//! What Echoic is made of, and under which licences.

use std::sync::{Arc, OnceLock};

use gpui::{AnyElement, Context, Div, div, prelude::*, px, rgb, uniform_list};
use gpui_component::input::Input;
use serde::Deserialize;

use super::{Page, Shell, style::*};
use crate::tr;

#[derive(Deserialize)]
struct Entry {
    kind: String,
    name: String,
    /// The maker, or the version of a library.
    by: String,
    licence: String,
    link: String,
    /// Places in `Licences::texts`.
    texts: Vec<usize>,
}

#[derive(Deserialize, Default)]
struct Licences {
    entries: Vec<Entry>,
    texts: Vec<String>,
}

/// Written by `scripts/licenses.py`.
fn licences() -> &'static Licences {
    static ALL: OnceLock<Licences> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/licenses.json")).unwrap_or_default()
    })
}

/// Lines short enough for the window, broken between words.
fn wrap(text: &str) -> Vec<String> {
    const WIDTH: usize = 110;
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.chars().count() <= WIDTH {
            lines.push(line.to_owned());
            continue;
        }
        let mut current = String::new();
        for word in line.split_whitespace() {
            if !current.is_empty() && current.chars().count() + word.chars().count() >= WIDTH {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        lines.push(current);
    }
    lines
}

impl Shell {
    pub(super) fn licences_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let all = licences();
        let page = div()
            .flex_1()
            .min_h_0()
            .mx(px(14.))
            .mb(px(14.))
            .rounded(px(14.))
            .bg(rgb(t().screen))
            .border_1()
            .border_color(rgb(t().rim))
            .overflow_hidden()
            .px(px(43.))
            .pt(px(28.))
            .flex()
            .flex_col()
            .gap(px(14.));
        if let Some(entry) = self.licence.and_then(|i| all.entries.get(i)) {
            return page.child(self.licence_text(entry)).into_any_element();
        }
        let wanted = self.licence_search.read(cx).value().trim().to_lowercase();
        let matching: Vec<usize> = (0..all.entries.len())
            .filter(|&i| {
                let e = &all.entries[i];
                format!("{} {}", e.name, e.licence)
                    .to_lowercase()
                    .contains(&wanted)
            })
            .collect();
        page.child(
            div()
                .flex()
                .items_center()
                .gap(px(20.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(heading(tr!("settings.licences")))
                        .child(note(tr!("licences.about"))),
                )
                .child(div().w(px(260.)).child(Input::new(&self.licence_search))),
        )
        .child(
            uniform_list(
                "licences",
                matching.len(),
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|i| s.licence_row(matching[i], cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0(),
        )
        .into_any_element()
    }

    fn licence_row(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let entry = &licences().entries[index];
        let kind = match entry.kind.as_str() {
            "models" => tr!("licences.models"),
            "data" => tr!("licences.data"),
            "audio" => tr!("licences.audio"),
            "font" => tr!("licences.font"),
            "icons" => tr!("licences.icons"),
            _ => tr!("licences.library"),
        };
        let link = entry.link.as_str();
        div()
            .h(px(62.))
            .w_full()
            .border_t_1()
            .border_color(rgb(t().line))
            .flex()
            .items_center()
            .gap(px(20.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.))
                            .line_height(px(23.))
                            .child(entry.name.clone()),
                    )
                    .child(note(format!("{kind}{}{}", tr!("common.comma"), entry.by)).truncate()),
            )
            .child(
                div()
                    .id(("link", index))
                    .role(gpui::Role::Link)
                    .aria_label(link)
                    .w(px(350.))
                    .truncate()
                    .text_size(px(14.))
                    .text_color(rgb(t().accent_ink))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(move |_, _, cx| cx.open_url(link))
                    .child(link.trim_start_matches("https://")),
            )
            .child(
                div().w(px(250.)).flex().justify_end().child(
                    div()
                        .id(("licence", index))
                        .role(gpui::Role::Button)
                        .aria_label(entry.licence.clone())
                        .tab_index(0)
                        .max_w_full()
                        .truncate()
                        .px(px(12.))
                        .py(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(t().line))
                        .text_size(px(14.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(t().hover)))
                        .focus_visible(|s| s.text_color(rgb(t().accent)))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.licence = Some(index);
                            cx.notify();
                        }))
                        .child(entry.licence.clone()),
                ),
            )
    }

    fn licence_text(&self, entry: &'static Entry) -> AnyElement {
        let texts: Vec<&str> = entry
            .texts
            .iter()
            .filter_map(|&i| licences().texts.get(i).map(String::as_str))
            .collect();
        // Long notices have thousands of lines, so only those in sight are drawn.
        let lines = Arc::new(wrap(&texts.join("\n\n\n")));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(heading(entry.name.clone()).truncate())
                            .child(note(format!(
                                "{}{}{}",
                                entry.by,
                                tr!("common.comma"),
                                entry.licence
                            ))),
                    )
                    .child(button(
                        "website",
                        tr!("licences.website"),
                        move |_, _, cx| cx.open_url(&entry.link),
                    )),
            )
            .child(if texts.is_empty() {
                note(tr!("licences.no_text")).into_any_element()
            } else {
                uniform_list("licence-text", lines.len(), move |range, _, _| {
                    range
                        .map(|i| {
                            div()
                                .h(px(20.))
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .whitespace_nowrap()
                                .child(lines[i].clone())
                        })
                        .collect::<Vec<_>>()
                })
                .flex_1()
                .min_h_0()
                .pb(px(20.))
                .into_any_element()
            })
            .into_any_element()
    }

    pub fn open_licences(&mut self, cx: &mut Context<Self>) {
        self.licence = None;
        self.go(Page::Licences, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_a_licence_and_a_link() {
        let all = licences();
        assert!(all.entries.len() > 500);
        for e in &all.entries {
            assert!(
                !e.licence.is_empty() && e.link.starts_with("http"),
                "{}",
                e.name
            );
            assert!(e.texts.iter().all(|t| *t < all.texts.len()), "{}", e.name);
        }
        for kind in ["models", "data", "audio", "font", "icons", "library"] {
            assert!(all.entries.iter().any(|e| e.kind == kind), "{kind}");
        }
    }

    #[test]
    fn long_lines_are_broken() {
        let lines = wrap(&format!("short\n\n{}", "word ".repeat(60)));
        assert_eq!(&lines[..2], ["short", ""]);
        assert!(lines.len() > 3 && lines.iter().all(|l| l.len() <= 110));
    }
}
