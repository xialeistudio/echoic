//! Everything you have imported.

use gpui::{AnyElement, Context, Div, ExternalPaths, Stateful, Window, div, prelude::*, px, rgb};
use gpui_component::input::{Input, InputEvent, InputState};

use super::{Import, Page, Shell, Stage, style::*};
use crate::{store::Lesson, tr};

/// What the button that opens a lesson says.
pub(super) fn practise_label(lesson: &Lesson) -> &'static str {
    if lesson.practised > 0 || lesson.position > 0 {
        tr!("lesson.continue")
    } else {
        tr!("lesson.start")
    }
}

impl Shell {
    pub(super) fn lessons_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let head = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .mb(px(14.))
            .child(heading(tr!("nav.lessons")).flex_1())
            .child(button(
                "browse",
                tr!("lesson.browse"),
                cx.listener(|s, _, _, cx| s.go(Page::Gallery, cx)),
            ))
            .child(primary(
                "import",
                tr!("lesson.import"),
                cx.listener(|s, _, _, cx| s.choose_files(cx)),
            ));
        let empty = self.lessons.is_empty() && self.imports.is_empty();
        // An import that already has a lesson is shown on that lesson's row.
        let pending = self.imports.iter().filter(|i| i.lesson.is_none());
        let content = div()
            .id("drop")
            .min_h_full()
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| {
                for path in paths.paths() {
                    s.import_file(path.clone(), cx);
                }
            }))
            .drag_over::<ExternalPaths>(|s, _, _, _| s.bg(rgb(t().hover)))
            .child(head)
            .children(pending.map(|i| self.import_row(i, cx)))
            .children(self.lessons.iter().map(|l| self.lesson_row(l, cx)))
            .when(empty, |s| {
                s.child(
                    div()
                        .py(px(120.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.))
                        .child(heading(tr!("lesson.empty")))
                        .child(note(tr!("lesson.empty_hint")))
                        .child(
                            button(
                                "sample",
                                tr!("home.sample"),
                                cx.listener(|s, _, _, cx| s.open_sample(cx)),
                            )
                            .mt(px(12.)),
                        ),
                )
            });
        self.screen("lessons", content)
    }

    fn row(&self) -> Div {
        div()
            .border_t_1()
            .border_color(rgb(t().line))
            .py(px(14.))
            .flex()
            .items_center()
            .gap(px(20.))
    }

    fn import_row(&self, import: &Import, cx: &mut Context<Self>) -> Div {
        let id = import.id;
        let failed = matches!(import.stage(), Stage::Failed(_));
        self.row()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(17.))
                            .child(import.title.clone()),
                    )
                    .child(note(import.describe()).when(failed, |s| s.text_color(rgb(t().wrong)))),
            )
            .when(!failed, |s| {
                s.child(
                    div()
                        .w(px(200.))
                        .child(meter(import.progress.fraction(), t().accent)),
                )
            })
            .when(failed, |s| {
                s.child(button(
                    ("dismiss", id as usize),
                    tr!("common.close"),
                    cx.listener(move |s, _, _, cx| {
                        s.imports.retain(|i| i.id != id);
                        cx.notify();
                    }),
                ))
            })
    }

    fn lesson_row(&self, lesson: &Lesson, cx: &mut Context<Self>) -> AnyElement {
        let id = lesson.id;
        let key = id as usize;
        if self.deleting == Some(id) {
            return self
                .row()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(17.))
                                .child(tr!("lesson.delete_question", title = lesson.title)),
                        )
                        .child(note(tr!("lesson.delete_hint"))),
                )
                .child(button(
                    ("keep", key),
                    tr!("common.cancel"),
                    cx.listener(|s, _, _, cx| {
                        s.deleting = None;
                        cx.notify();
                    }),
                ))
                .child(
                    button(
                        ("delete", key),
                        tr!("common.delete"),
                        cx.listener(move |s, _, _, cx| {
                            if let Err(e) = s.store.delete_lesson(id) {
                                s.notice = Some(
                                    tr!("notice.delete_failed", why = format!("{e:#}")).into(),
                                );
                            }
                            s.imports.retain(|i| i.lesson != Some(id));
                            s.tidy(true);
                            s.deleting = None;
                            s.reload();
                            cx.notify();
                        }),
                    )
                    .text_color(rgb(t().wrong)),
                )
                .into_any_element();
        }

        let import = self.imports.iter().find(|i| i.lesson == Some(id));
        let working = import.is_some_and(|i| !matches!(i.stage(), Stage::Failed(_)));
        let count = lesson.sentences.as_ref().map(Vec::len);
        let status = match (import, count) {
            (Some(import), _) => import.describe(),
            (None, Some(count)) => tr!("lesson.count", n = count),
            (None, None) => tr!("lesson.uncut").into(),
        };
        let title: AnyElement = match &self.renaming {
            Some((renaming, input)) if *renaming == id => div()
                .w(px(420.))
                .child(Input::new(input))
                .into_any_element(),
            _ => div()
                .truncate()
                .text_size(px(17.))
                .child(lesson.title.clone())
                .into_any_element(),
        };
        let open = count.is_some() && self.renaming.as_ref().is_none_or(|r| r.0 != id);
        self.row()
            .child(
                div()
                    .id(("lesson", key))
                    .flex_1()
                    .min_w_0()
                    .when(open, |s| {
                        s.cursor_pointer()
                            .hover(|s| s.text_color(rgb(t().accent)))
                            .on_click(cx.listener(move |s, _, _, cx| s.open_lesson(id, cx)))
                    })
                    .child(title)
                    .child(note(format!(
                        "{}{}{status}",
                        lesson.origin(),
                        tr!("common.comma")
                    ))),
            )
            .child(length_and_size(lesson.duration, lesson.size))
            .when(working, |s| {
                let done = import.map_or(0., |i| i.progress.fraction());
                s.child(div().w(px(200.)).child(meter(done, t().accent)))
            })
            .when_some(count.filter(|_| !working), |s, count| {
                let read = lesson.practised.min(count);
                s.child(
                    div()
                        .w(px(150.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(note(tr!("lesson.practised", n = read, total = count)))
                        .child(meter(read as f32 / count.max(1) as f32, t().accent)),
                )
                .child(
                    div()
                        .w(px(44.))
                        .text_right()
                        .text_size(px(20.))
                        .font_weight(BOLD)
                        .child(lesson.score.map_or(String::new(), |s| format!("{s:.0}"))),
                )
            })
            .child(
                self.text_button(("rename", key), tr!("lesson.rename"))
                    .on_click(
                        cx.listener(move |s, _, window, cx| s.start_renaming(id, window, cx)),
                    ),
            )
            .when(!working, |s| {
                s.child(
                    self.text_button(("remove", key), tr!("common.delete"))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.deleting = Some(id);
                            cx.notify();
                        })),
                )
            })
            .when(open, |s| {
                s.child(button(
                    ("open", key),
                    practise_label(lesson),
                    cx.listener(move |s, _, _, cx| s.open_lesson(id, cx)),
                ))
            })
            .when(count.is_none() && !working, |s| {
                s.child(button(
                    ("cut", key),
                    tr!("lesson.cut"),
                    cx.listener(move |s, _, _, cx| s.cut(id, cx)),
                ))
            })
            .into_any_element()
    }

    pub(super) fn text_button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &'static str,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .role(gpui::Role::Button)
            .aria_label(label)
            .tab_index(0)
            .flex_none()
            .px(px(8.))
            .py(px(6.))
            .rounded(px(6.))
            .text_size(px(14.))
            .text_color(rgb(t().mute))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(t().ink)).bg(rgb(t().hover)))
            .focus_visible(|s| s.text_color(rgb(t().accent)))
            .child(label)
    }

    fn start_renaming(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lesson) = self.lessons.iter().find(|l| l.id == id) else {
            return;
        };
        let title = lesson.title.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.subscribe(&input, move |s, input, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                || s.renaming.as_ref().is_none_or(|r| r.0 != id)
            {
                return;
            }
            let title = input.read(cx).value().trim().to_owned();
            if !title.is_empty()
                && let Err(e) = s.store.rename_lesson(id, &title)
            {
                s.notice = Some(tr!("notice.rename_failed", why = format!("{e:#}")).into());
            }
            s.renaming = None;
            s.reload();
            cx.notify();
        })
        .detach();
        self.renaming = Some((id, input));
        cx.notify();
    }
}
