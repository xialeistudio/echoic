//! What you did, and where to go on.

use chrono::{Datelike, Days, Local, NaiveDate};
use gpui::{AnyElement, Context, Div, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_component::tooltip::Tooltip;

use super::{Page, Shell, flame::flame, lessons::practise_label, practice::sound_tile, style::*};
use crate::{
    store::{Lesson, Period},
    tr,
};

/// Fixed steps, so a day keeps its colour as the year goes on.
fn shade(count: usize) -> u32 {
    t().heat[match count {
        0 => 0,
        1..=9 => 1,
        10..=24 => 2,
        25..=49 => 3,
        _ => 4,
    }]
}

/// Weeks as columns starting on Monday; the last column holds today.
fn weeks(today: NaiveDate) -> Vec<[Option<NaiveDate>; 7]> {
    let monday = today - Days::new(today.weekday().num_days_from_monday() as u64);
    (0..53u64)
        .map(|w| {
            let start = monday - Days::new(7 * (52 - w));
            std::array::from_fn(|d| Some(start + Days::new(d as u64)).filter(|d| *d <= today))
        })
        .collect()
}

impl Shell {
    pub(super) fn home_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let today = Local::now().date_naive();
        let next = self.lessons.iter().find(|l| l.sentences.is_some());
        let width: f32 = window.viewport_size().width.into();
        let content = div()
            .flex()
            .flex_col()
            .gap(px(30.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(40.))
                    .child(self.streak())
                    .child(match next {
                        Some(lesson) => self.next_lesson(lesson, cx),
                        None => self.first_steps(cx),
                    }),
            )
            .child(self.totals())
            .child(self.year(today, width - 28. - 88.))
            .child(
                div()
                    .flex()
                    .gap(px(56.))
                    .child(self.weak_sounds(today, cx))
                    .child(self.recent(cx)),
            );
        self.screen("home", content)
    }

    /// Days in a row, and how far today's goal is.
    fn streak(&self) -> Div {
        let (streak, today) = (self.stats.streak, self.stats.today.count);
        let done = today as f32 / self.goal.max(1) as f32;
        let sub = if done >= 1. {
            tr!("home.goal_met", n = today)
        } else {
            tr!("home.goal", n = today, goal = self.goal)
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(24.))
            .child(flame(76.))
            .child(
                div()
                    .min_w_0()
                    .child(note(tr!("home.streak")).text_size(px(15.)))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .font_weight(BOLD)
                            .child(
                                div()
                                    .text_size(px(52.))
                                    .line_height(px(56.))
                                    .child(format!("{streak}")),
                            )
                            .child(div().text_size(px(22.)).child(tr!("home.days", n = streak))),
                    )
                    .child(note(sub).mb(px(6.)))
                    .child(meter(done, t().accent).max_w(px(240.))),
            )
    }

    fn next_lesson(&self, lesson: &Lesson, cx: &mut Context<Self>) -> Div {
        let (id, count) = (lesson.id, lesson.sentences.as_ref().map_or(0, Vec::len));
        div()
            .flex()
            .items_center()
            .gap(px(20.))
            .child(
                div()
                    .w(px(330.))
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(BOLD)
                            .child(lesson.title.clone()),
                    )
                    .child(meter(
                        (lesson.position + 1) as f32 / count.max(1) as f32,
                        t().accent,
                    ))
                    .child(note(tr!(
                        "lesson.place",
                        n = lesson.position + 1,
                        total = count
                    ))),
            )
            .child(primary(
                "continue",
                practise_label(lesson),
                cx.listener(move |s, _, _, cx| s.open_lesson(id, cx)),
            ))
    }

    fn first_steps(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .gap(px(10.))
            .child(button(
                "import",
                tr!("lesson.import"),
                cx.listener(|s, _, _, cx| s.choose_files(cx)),
            ))
            .child(button(
                "sample",
                tr!("home.sample"),
                cx.listener(|s, _, _, cx| s.open_sample(cx)),
            ))
            .child(primary(
                "browse",
                tr!("lesson.browse"),
                cx.listener(|s, _, _, cx| s.go(Page::Gallery, cx)),
            ))
    }

    fn days_this_week(&self) -> usize {
        let today = Local::now().date_naive();
        (0..7)
            .filter(|&n| self.stats.days.contains_key(&(today - Days::new(n))))
            .count()
    }

    fn totals(&self) -> Div {
        let score = |p: &Period| match p.score {
            Some(score) => tr!("home.average", n = format!("{score:.0}")),
            None => tr!("home.unscored").into(),
        };
        let s = &self.stats;
        let cells = [
            (
                tr!("home.today"),
                format!("{}", s.today.count),
                tr!("home.times", n = s.today.count),
                score(&s.today),
            ),
            (
                tr!("home.week"),
                format!("{}", s.week.count),
                tr!("home.times", n = s.week.count),
                score(&s.week),
            ),
            (
                tr!("home.total"),
                format!("{}", s.total.count),
                tr!("home.times", n = s.total.count),
                score(&s.total),
            ),
            (
                tr!("home.learned"),
                format!("{}", s.days.len()),
                tr!("home.days", n = s.days.len()),
                tr!("home.week_days", n = self.days_this_week()),
            ),
        ];
        div()
            .flex()
            .border_t_1()
            .border_b_1()
            .border_color(rgb(t().line))
            .py(px(18.))
            .children(
                cells
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, value, unit, sub))| {
                        div()
                            .flex_1()
                            .when(i > 0, |s| {
                                s.border_l_1().border_color(rgb(t().line)).pl(px(26.))
                            })
                            .child(note(name))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .text_size(px(32.))
                                            .line_height(px(42.))
                                            .font_weight(BOLD)
                                            .child(value),
                                    )
                                    .child(unit),
                            )
                            .child(note(sub))
                    }),
            )
    }

    fn year(&self, today: NaiveDate, width: f32) -> Div {
        const LABELS: f32 = 34.;
        const GAP: f32 = 4.;
        let weeks = weeks(today);
        let cell = ((width - LABELS) / weeks.len() as f32 - GAP)
            .floor()
            .clamp(8., 17.);
        let pitch = cell + GAP;
        let months_of_year: Vec<&'static str> = tr!("home.months").split(',').collect();
        let names = &months_of_year;
        let mut months = div().relative().h(px(20.)).ml(px(LABELS));
        let mut last = None;
        for (i, week) in weeks.iter().enumerate() {
            let Some(day) = week[0] else { continue };
            // The first column is usually the tail of a month and has no room for a name.
            if last.is_some_and(|m| m != day.month()) && i + 2 < weeks.len() {
                months = months.child(
                    note(names[day.month0() as usize])
                        .absolute()
                        .text_size(px(12.))
                        .left(px(i as f32 * pitch)),
                );
            }
            last = Some(day.month());
        }
        let weekdays: Vec<&'static str> = tr!("home.weekdays").split(',').collect();
        let grid = div()
            .flex()
            .child(
                div()
                    .w(px(LABELS))
                    .flex_none()
                    .children(weekdays.into_iter().map(|n| {
                        note(n)
                            .h(px(pitch))
                            .text_size(px(12.))
                            .line_height(px(cell))
                    })),
            )
            .children(weeks.into_iter().enumerate().map(|(w, week)| {
                div()
                    .w(px(pitch))
                    .flex_none()
                    .children(week.into_iter().enumerate().map(|(d, day)| {
                        let cell = div().size(px(cell)).mb(px(GAP)).rounded(px(3.));
                        let Some(day) = day else {
                            return cell.into_any_element();
                        };
                        let period = self.stats.days.get(&day).copied().unwrap_or_default();
                        let month = months_of_year[day.month0() as usize];
                        let date = tr!("home.date", month = month, day = day.day());
                        let text = match period.score {
                            Some(score) => tr!(
                                "home.day_score",
                                date = date,
                                n = period.count,
                                score = format!("{score:.0}")
                            ),
                            None => tr!("home.day_none", date = date),
                        };
                        cell.id(w * 7 + d)
                            .bg(rgb(shade(period.count)))
                            .hover(|s| s.border_1().border_color(rgb(t().ink)))
                            .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
                            .into_any_element()
                    }))
            }));
        let legend = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(note(tr!("home.less")).text_size(px(12.)))
            .children(
                t().heat
                    .map(|s| div().size(px(12.)).rounded(px(3.)).bg(rgb(s))),
            )
            .child(note(tr!("home.more")).text_size(px(12.)));
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(px(8.))
                    .child(heading(tr!("home.history")))
                    .child(legend),
            )
            .child(months)
            .child(grid)
    }

    fn weak_sounds(&self, today: NaiveDate, cx: &mut Context<Self>) -> Div {
        let column = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(heading(tr!("home.weak")));
        if self.stats.weak.is_empty() {
            return column.child(note(tr!("home.weak_empty")));
        }
        column.children(self.stats.weak.iter().take(3).enumerate().map(|(i, weak)| {
            let sound = weak.sound.clone();
            let days = weak.due.map(|day| (day - today).num_days());
            let about = match days {
                Some(..=0) => tr!("review.due").to_owned(),
                Some(1) => tr!("review.tomorrow").to_owned(),
                Some(n) => tr!("review.later", n = n),
                None => tr!("home.missed", n = weak.count),
            };
            let due = days.is_some_and(|n| n <= 0);
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(sound_tile(&weak.sound, 42.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(weak.words.join("  ")))
                        .child(note(about).when(due, |s| s.text_color(rgb(t().accent_ink)))),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(BOLD)
                        .child(format!("{:.0}", weak.score)),
                )
                .child(button(
                    ("drill", i),
                    tr!("home.drill"),
                    cx.listener(move |s, _, _, cx| s.start_drill(&sound, cx)),
                ))
        }))
    }

    fn recent(&self, cx: &mut Context<Self>) -> Div {
        let column = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(heading(tr!("home.recent")).mb(px(8.)));
        let practised: Vec<&Lesson> = self.lessons.iter().filter(|l| l.practised > 0).collect();
        if practised.is_empty() {
            return column.child(note(tr!("home.recent_empty")));
        }
        column.children(practised.into_iter().take(3).map(|lesson| {
            let id = lesson.id;
            let count = lesson.sentences.as_ref().map_or(0, Vec::len);
            div()
                .id(("recent", id as usize))
                .role(gpui::Role::Button)
                .aria_label(lesson.title.clone())
                .mx(px(-10.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(14.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(t().hover)))
                .on_click(cx.listener(move |s, _, _, cx| s.open_lesson(id, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(lesson.title.clone()))
                        .child(note(tr!(
                            "lesson.practised",
                            n = lesson.practised,
                            total = count
                        ))),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(BOLD)
                        .child(lesson.score.map_or(String::new(), |s| format!("{s:.0}"))),
                )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_ends_today() {
        let today: NaiveDate = "2027-01-01".parse().unwrap();
        let weeks = weeks(today);
        assert_eq!(weeks.len(), 53);
        assert_eq!(weeks[52][4], Some(today));
        assert_eq!(weeks[52][5], None);
        assert_eq!(weeks[0][0], "2025-12-29".parse().ok());
        assert_eq!(weeks.iter().flatten().flatten().count(), 52 * 7 + 5);
    }
}
