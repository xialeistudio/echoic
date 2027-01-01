//! Correcting the sentences a lesson was cut into.

use gpui::{AnyElement, Context, Div, Entity, Window, div, prelude::*, px, rgb};
use gpui_component::input::{Textarea, TextareaState};

use super::{Practice, Shell, style::*};
use crate::{
    asr::Sentence,
    audio::{LESSON_RATE, quietest},
    score::split_words,
    tr,
};

use super::practice::guess_timing;

/// Recordings may last 30 seconds, and the learner needs a moment to start.
const LONGEST: f64 = 28.;

pub struct Edit {
    input: Entity<TextareaState>,
    error: Option<String>,
}

/// One space between words, no line breaks.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text before and after the cursor. Inside a word the cut moves to the start of that word.
fn cut_at(text: &str, cursor: usize) -> Option<(String, String)> {
    let mut at = cursor.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let inside = |at: usize| {
        let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
        !space(text[..at].chars().next_back()) && !space(text[at..].chars().next())
    };
    while inside(at) {
        at -= text[..at].chars().next_back().map_or(1, char::len_utf8);
    }
    let (left, right) = (tidy(&text[..at]), tidy(&text[at..]));
    let words = |s: &str| !split_words(s).is_empty();
    (words(&left) && words(&right)).then_some((left, right))
}

/// Seconds into the clip where the first `words` words end.
fn cut_time(timing: &[(f64, f64)], words: usize, clip: &[f32]) -> f64 {
    let (before, after) = (timing[words - 1], timing[words]);
    let middle = (before.1 + after.0) / 2.;
    let from = (middle - 0.3).max((before.0 + 0.1).min(middle));
    let to = (middle + 0.3).min((after.1 - 0.1).max(middle));
    quietest(clip, LESSON_RATE, from, to)
}

impl Shell {
    pub fn start_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop(cx);
        let Some(p) = &self.practice else { return };
        let text = p.text().to_owned();
        let input = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
        input.update(cx, |input, cx| input.focus(window, cx));
        self.editing = Some(Edit { input, error: None });
        cx.notify();
    }

    pub fn stop_editing(&mut self, cx: &mut Context<Self>) {
        self.editing = None;
        self.refocus = true;
        cx.notify();
    }

    fn edit_error(&mut self, why: impl Into<String>, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.editing {
            edit.error = Some(why.into());
        }
        cx.notify();
    }

    /// What has been typed, and where the cursor is.
    fn typed(&self, cx: &Context<Self>) -> (String, usize) {
        self.editing.as_ref().map_or_else(Default::default, |edit| {
            let input = edit.input.read(cx);
            (input.value().to_string(), input.cursor())
        })
    }

    pub fn save_edit(&mut self, cx: &mut Context<Self>) {
        let text = tidy(&self.typed(cx).0);
        if split_words(&text).is_empty() {
            return self.edit_error(tr!("edit.empty"), cx);
        }
        let Some(p) = &self.practice else { return };
        if text == p.text() {
            return self.stop_editing(cx);
        }
        let i = p.index;
        self.replace_sentences(
            i..i + 1,
            |old| {
                vec![Sentence {
                    text,
                    ..old[0].clone()
                }]
            },
            i,
            cx,
        );
    }

    pub fn split_sentence(&mut self, cx: &mut Context<Self>) {
        let (typed, cursor) = self.typed(cx);
        let Some((left, right)) = cut_at(&typed, cursor) else {
            return self.edit_error(tr!("edit.split_where"), cx);
        };
        let Some(p) = &self.practice else { return };
        let first = split_words(&left).len();
        let all = first + split_words(&right).len();
        let seconds = p.clip.len() as f64 / LESSON_RATE as f64;
        let timing = if p.timing.len() == all {
            p.timing.clone()
        } else {
            // Words were added or removed, so their times are unknown.
            guess_timing(&format!("{left} {right}"), seconds)
        };
        let at = cut_time(&timing, first, &p.clip);
        let i = p.index;
        let parts = |old: &[Sentence]| {
            let cut = old[0].start + at;
            vec![
                Sentence {
                    text: left,
                    start: old[0].start,
                    end: cut,
                },
                Sentence {
                    text: right,
                    start: cut,
                    end: old[0].end,
                },
            ]
        };
        self.replace_sentences(i..i + 1, parts, i, cx);
    }

    /// Join with the sentence before or after. Text typed so far is kept.
    pub fn merge_sentence(&mut self, with_next: bool, cx: &mut Context<Self>) {
        let typed = tidy(&self.typed(cx).0);
        if split_words(&typed).is_empty() {
            return self.edit_error(tr!("edit.empty"), cx);
        }
        let Some(p) = &self.practice else { return };
        let first = if with_next {
            p.index
        } else {
            p.index.wrapping_sub(1)
        };
        let Some(pair) = p
            .lesson
            .sentences
            .as_ref()
            .and_then(|all| all.get(first..first.checked_add(2)?))
        else {
            return;
        };
        if pair[1].end - pair[0].start > LONGEST {
            return self.edit_error(tr!("edit.too_long"), cx);
        }
        let join = |old: &[Sentence]| {
            let text = if with_next {
                format!("{typed} {}", old[1].text)
            } else {
                format!("{} {typed}", old[0].text)
            };
            vec![Sentence {
                text,
                start: old[0].start,
                end: old[1].end,
            }]
        };
        self.replace_sentences(first..first + 2, join, first, cx);
    }

    /// Swap the sentences at `range` for new ones, store the lesson and show sentence `show`.
    fn replace_sentences(
        &mut self,
        range: std::ops::Range<usize>,
        make: impl FnOnce(&[Sentence]) -> Vec<Sentence>,
        show: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = &mut self.practice else { return };
        let Some(mut all) = p.lesson.sentences.clone() else {
            return;
        };
        let new = make(&all[range.clone()]);
        let shift = new.len() as i64 - range.len() as i64;
        all.splice(range.clone(), new);
        let lesson = p.lesson.id;
        if let Err(e) = self.store.edit_sentences(lesson, &all, range, shift) {
            return self.edit_error(tr!("edit.failed", why = format!("{e:#}")), cx);
        }
        p.lesson.sentences = Some(all);
        // Word positions are remembered by place, and places have moved.
        self.timings.retain(|key, _| key.0 != lesson);
        self.tidy(false);
        self.stop_editing(cx);
        self.reload();
        self.show_sentence(show, cx);
    }

    pub(super) fn editor(&self, edit: &Edit) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(heading(tr!("edit.title")))
            .child(
                Textarea::new(&edit.input)
                    .h(px(190.))
                    .text_size(px(30.))
                    .line_height(px(40.))
                    .aria_label(tr!("edit.title")),
            )
            .child(match &edit.error {
                Some(why) => note(why.clone()).text_color(rgb(t().wrong)),
                None => note(tr!("edit.hint")),
            })
    }

    pub(super) fn edit_buttons(&self, p: &Practice, cx: &mut Context<Self>) -> AnyElement {
        let last = p.lesson.sentences.as_ref().map_or(0, Vec::len);
        div()
            .flex_none()
            .h(px(178.))
            .border_t_1()
            .border_color(rgb(t().line))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(button(
                "split",
                tr!("edit.split"),
                cx.listener(|s, _, _, cx| s.split_sentence(cx)),
            ))
            .when(p.index > 0, |s| {
                s.child(button(
                    "merge-previous",
                    tr!("edit.merge_previous"),
                    cx.listener(|s, _, _, cx| s.merge_sentence(false, cx)),
                ))
            })
            .when(p.index + 1 < last, |s| {
                s.child(button(
                    "merge-next",
                    tr!("edit.merge_next"),
                    cx.listener(|s, _, _, cx| s.merge_sentence(true, cx)),
                ))
            })
            .child(div().flex_1())
            .child(button(
                "cancel-edit",
                tr!("common.cancel"),
                cx.listener(|s, _, _, cx| s.stop_editing(cx)),
            ))
            .child(primary(
                "save-edit",
                tr!("common.save"),
                cx.listener(|s, _, _, cx| s.save_edit(cx)),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_between_words() {
        let cut = |text: &str, at| cut_at(text, at).map(|(a, b)| format!("{a}|{b}"));
        assert_eq!(cut("Think so. Yes.", 9).as_deref(), Some("Think so.|Yes."));
        assert_eq!(cut("Think so. Yes.", 10).as_deref(), Some("Think so.|Yes."));
        // In the middle of a word, and of a letter.
        assert_eq!(cut("Think so. Yes.", 12).as_deref(), Some("Think so.|Yes."));
        assert_eq!(cut("a “b”", 3).as_deref(), Some("a|“b”"));
        assert_eq!(cut("Think\n so", 6).as_deref(), Some("Think|so"));
        for at in [0, 3, 14, 99] {
            assert_eq!(cut("Think   ", at), None, "{at}");
        }
    }

    #[test]
    fn cuts_the_sound_in_the_pause() {
        let rate = LESSON_RATE as usize;
        let mut clip = vec![0.3f32; 2 * rate];
        clip[rate * 11 / 10..rate * 12 / 10].fill(0.);
        let at = cut_time(&[(0., 0.9), (1., 2.)], 1, &clip);
        assert!((1.1..=1.2).contains(&at), "{at}");
    }
}
