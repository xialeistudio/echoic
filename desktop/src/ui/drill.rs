//! Practising one sound with sentences from every lesson.

use std::collections::HashMap;

use chrono::{Datelike, Days, Local};
use gpui::Context;

use super::{Page, Practice, Shell};
use crate::{drill, phonetics, score::Report, tr};

/// The set of sentences being practised.
pub struct Drill {
    pub sound: String,
    /// Lesson and place of every sentence.
    pub set: Vec<(i64, usize)>,
    pub at: usize,
    /// How often the sound was right, and said, in each sentence read so far.
    results: HashMap<usize, (usize, usize)>,
}

impl Shell {
    pub fn start_drill(&mut self, sound: &str, cx: &mut Context<Self>) {
        let today = Local::now().date_naive();
        let missed = self.store.missed(sound).unwrap_or_default();
        let day = today.num_days_from_ce() as u64;
        let set = drill::choose(&self.lessons, &self.lexicon, sound, &missed, day);
        let first = set.first().copied();
        let lesson = first.and_then(|(id, _)| self.lessons.iter().find(|l| l.id == id));
        let (Some((_, index)), Some(lesson)) = (first, lesson) else {
            self.notice = Some(tr!("drill.none", sound = phonetics::symbol(sound)).into());
            return cx.notify();
        };
        let mut practice = Practice::new(lesson.clone(), index);
        practice.drill = Some(Drill {
            sound: sound.into(),
            set,
            at: 0,
            results: HashMap::new(),
        });
        self.practice = Some(practice);
        self.page = Page::Practice;
        self.notice = None;
        self.refocus = true;
        self.show_sentence(index, cx);
    }

    /// Go to another sentence of the set.
    pub(super) fn show_drill(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(p) = &mut self.practice else { return };
        let Some(drill) = &mut p.drill else { return };
        let Some(&(id, index)) = drill.set.get(at) else {
            return;
        };
        let Some(lesson) = self.lessons.iter().find(|l| l.id == id) else {
            return;
        };
        let forward = at >= drill.at;
        drill.at = at;
        p.lesson = lesson.clone();
        self.show_sentence(index, cx);
        if let Some(p) = &mut self.practice {
            p.forward = forward;
        }
    }

    /// Count a result. After the last sentence of the set, plan the next review and say so.
    pub(super) fn note_drill(&mut self, report: &Report) -> Option<String> {
        let drill = self.practice.as_mut()?.drill.as_mut()?;
        let counted = drill::tally(report, &drill.sound);
        // Reading a sentence again does not improve the set's result.
        let new = !drill.results.contains_key(&drill.at);
        drill.results.entry(drill.at).or_insert(counted);
        if !new || drill.results.len() < drill.set.len() {
            return None;
        }
        let sum = |pick: fn(&(usize, usize)) -> usize| drill.results.values().map(pick).sum();
        let (right, total): (usize, usize) = (sum(|r| r.0), sum(|r| r.1));
        let sound = drill.sound.clone();
        let (stage, days) = drill::next_review(self.store.review_stage(&sound), right, total);
        let due = Local::now().date_naive() + Days::new(days);
        if let Err(e) = self.store.set_review(&sound, stage, due) {
            eprintln!("cannot save the review: {e:#}");
        }
        let when = match days {
            1 => tr!("review.tomorrow").to_owned(),
            n => tr!("review.later", n = n),
        };
        Some(tr!(
            "drill.done",
            sound = phonetics::symbol(&sound),
            n = right,
            total = total,
            when = when
        ))
    }
}
