//! Free lessons from VOA and BBC Learning English.

use chrono::{Local, TimeZone};
use gpui::{AnyElement, Context, Div, div, prelude::*, px, rgb, uniform_list};
use gpui_component::input::Input;

use super::{Feed, Shell, Stage, lessons::practise_label, style::*};
use crate::{
    gallery::{Episode, LEVELS, Source},
    tr,
};

const ROW: f32 = 92.;

impl Shell {
    pub(super) fn gallery_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let filters = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(chip(
                "all-levels",
                tr!("gallery.all_levels"),
                self.level.is_none(),
                cx.listener(|s, _, _, cx| {
                    s.level = None;
                    cx.notify();
                }),
            ))
            .children((0..LEVELS).map(|level| {
                chip(
                    ("level", level),
                    tr!(&format!("level.{level}")),
                    self.level == Some(level),
                    cx.listener(move |s, _, _, cx| {
                        s.level = Some(level);
                        cx.notify();
                    }),
                )
            }))
            .child(div().w(px(18.)))
            .children([Source::Voa, Source::Bbc].map(|source| {
                let on = self.source == Some(source);
                chip(
                    source.label(),
                    source.label(),
                    on,
                    cx.listener(move |s, _, _, cx| {
                        s.source = if on { None } else { Some(source) };
                        cx.notify();
                    }),
                )
            }))
            .child(div().flex_1())
            .child(div().w(px(230.)).child(Input::new(&self.search)));

        let list = match &self.feed {
            Feed::Unloaded | Feed::Loading => message(tr!("gallery.loading"), None),
            Feed::Failed(why) => message(
                why,
                Some(button(
                    "retry",
                    tr!("common.retry"),
                    cx.listener(|s, _, _, cx| s.load_feed(true, cx)),
                )),
            ),
            Feed::Ready(episodes) => {
                let wanted = self.search.read(cx).value().to_lowercase();
                let episodes = episodes.clone();
                let matching: Vec<usize> = (0..episodes.len())
                    .filter(|&i| {
                        let e = &episodes[i];
                        self.level.is_none_or(|l| l == e.level())
                            && self.source.is_none_or(|s| s == e.source)
                            && (wanted.is_empty() || e.title.to_lowercase().contains(wanted.trim()))
                    })
                    .collect();
                if matching.is_empty() {
                    message(tr!("gallery.none"), None)
                } else {
                    uniform_list(
                        "episodes",
                        matching.len(),
                        cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                            range
                                .map(|i| s.episode_row(matching[i], &episodes[matching[i]], cx))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .into_any_element()
                }
            }
        };

        div()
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
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .child(heading(tr!("nav.gallery")))
                    .child(note(tr!("gallery.about")).flex_1())
                    .child(
                        self.text_button("refresh", tr!("gallery.refresh"))
                            .on_click(cx.listener(|s, _, _, cx| s.load_feed(true, cx))),
                    ),
            )
            .child(filters)
            .child(list)
            .into_any_element()
    }

    fn episode_row(&self, index: usize, episode: &Episode, cx: &mut Context<Self>) -> Div {
        let mut facts = vec![
            tr!(&format!("level.{}", episode.level())).to_owned(),
            format!("{} {}", episode.source.label(), episode.program),
        ];
        if let Some(date) = Local.timestamp_opt(episode.published, 0).single()
            && episode.published > 0
        {
            facts.push(date.format("%Y-%m-%d").to_string());
        }
        let lesson = self
            .lessons
            .iter()
            .find(|l| l.url.as_deref() == Some(&episode.url));
        let import = self
            .imports
            .iter()
            .find(|i| i.url.as_deref() == Some(&episode.url));
        let action = match (import, lesson) {
            (Some(import), _) if !matches!(import.stage(), Stage::Failed(_)) => {
                note(import.describe()).into_any_element()
            }
            (_, Some(lesson)) => {
                let id = lesson.id;
                button(
                    ("open", index),
                    practise_label(lesson),
                    cx.listener(move |s, _, _, cx| s.open_lesson(id, cx)),
                )
                .into_any_element()
            }
            (failed, None) => {
                let wanted = episode.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .when_some(failed, |s, import| {
                        s.child(
                            note(import.describe())
                                .max_w(px(260.))
                                .text_color(rgb(t().wrong)),
                        )
                    })
                    .child(button(
                        ("add", index),
                        if failed.is_some() {
                            tr!("common.retry")
                        } else {
                            tr!("gallery.add")
                        },
                        cx.listener(move |s, _, _, cx| s.import_episode(&wanted, cx)),
                    ))
                    .into_any_element()
            }
        };
        div()
            .h(px(ROW))
            .w_full()
            .border_t_1()
            .border_color(rgb(t().line))
            .flex()
            .items_center()
            .gap(px(24.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(17.))
                            .line_height(px(25.))
                            .child(episode.title.clone()),
                    )
                    .child(note(episode.description.clone()).truncate())
                    .child(note(facts.join(tr!("common.comma"))).text_size(px(13.))),
            )
            .child(length_and_size(episode.duration as f64, episode.size))
            .child(
                div()
                    .min_w(px(96.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(action),
            )
    }
}

fn message(text: &str, action: Option<gpui::Stateful<Div>>) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .child(note(text.to_owned()).text_size(px(16.)))
        .children(action)
        .into_any_element()
}
