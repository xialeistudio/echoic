//! The first start: get the models, try the microphone, read a first lesson.

use gpui::{AnyElement, Context, Div, IntoElement, Window, div, prelude::*, px, rgb};

use super::{Page, Shell, style::*};
use crate::{sample, tr};

impl Shell {
    pub(super) fn welcome_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.fonts.is_none() {
            self.read_fonts(window, cx);
        }
        if self.lists.is_none() {
            self.make_lists(window, cx);
        }
        let step = |n: usize, title: &'static str, about: &'static str, control: AnyElement| {
            div()
                .border_t_1()
                .border_color(rgb(t().line))
                .py(px(18.))
                .flex()
                .gap(px(18.))
                .child(
                    div()
                        .flex_none()
                        .size(px(32.))
                        .rounded_full()
                        .bg(rgb(t().accent_soft))
                        .text_color(rgb(t().accent_ink))
                        .font_weight(BOLD)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(format!("{n}")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(heading(title))
                        .child(note(about))
                        .child(control),
                )
        };
        let model = |s: &Self, which: usize, name, ready, cx: &mut Context<Self>| -> Div {
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .min_h(px(36.))
                        .flex()
                        .items_center()
                        .gap(px(20.))
                        .child(div().flex_1().min_w_0().child(name))
                        .child(s.model_control(which, ready, cx)),
                )
                .when(s.by_hand == Some(which), |d| {
                    d.child(s.instructions(which, cx).mb(px(0.)))
                })
        };
        let models = div()
            .mt(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(model(self, 0, tr!("settings.scoring"), self.can_score, cx))
            .child(model(
                self,
                1,
                tr!("settings.listening"),
                self.can_listen,
                cx,
            ))
            .child(
                div()
                    .min_h(px(36.))
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .child(note(tr!("settings.mirror_hint")).flex_1().min_w_0())
                    .child(self.mirror_choice(cx)),
            );
        let microphone = div()
            .mt(px(10.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.))
            .child(self.microphone_list())
            .child(self.microphone_test(cx));
        let content = div()
            .max_w(px(860.))
            .mx_auto()
            .flex()
            .flex_col()
            .child(self.language_choice(cx).mb(px(22.)))
            .child(
                div()
                    .text_size(px(34.))
                    .line_height(px(44.))
                    .font_weight(BOLD)
                    .child(tr!("welcome.title")),
            )
            .child(
                note(tr!("welcome.sub"))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .mt(px(4.))
                    .mb(px(22.)),
            )
            .child(step(
                1,
                tr!("welcome.models"),
                tr!("welcome.models_hint"),
                models.into_any_element(),
            ))
            .child(step(
                2,
                tr!("welcome.mic"),
                // Windows lets desktop apps use the microphone without asking.
                if cfg!(windows) {
                    tr!("welcome.mic_hint_windows")
                } else {
                    tr!("welcome.mic_hint")
                },
                microphone.into_any_element(),
            ))
            .child(step(
                3,
                tr!("welcome.sample"),
                tr!("welcome.sample_hint"),
                div()
                    .mt(px(12.))
                    .flex()
                    .gap(px(10.))
                    .child(primary(
                        "sample",
                        tr!("lesson.start"),
                        cx.listener(|s, _, _, cx| s.open_sample(cx)),
                    ))
                    .child(button(
                        "later",
                        tr!("welcome.later"),
                        cx.listener(|s, _, _, cx| s.go(Page::Home, cx)),
                    ))
                    .into_any_element(),
            ));
        self.screen("welcome", content)
    }

    /// Open the short lesson that comes with the app.
    pub fn open_sample(&mut self, cx: &mut Context<Self>) {
        self.save("welcomed", "1");
        match sample::install(&self.store) {
            Ok(id) => {
                self.reload();
                self.open_lesson(id, cx);
            }
            Err(e) => {
                self.notice = Some(tr!("notice.sample_failed", why = format!("{e:#}")).into());
                cx.notify();
            }
        }
    }
}
