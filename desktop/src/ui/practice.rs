//! Listen to a sentence, repeat it, see which sounds to fix.

use std::{
    f32::consts::TAU,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, Context, Div, HighlightStyle, IntoElement, Styled, StyledText, Task, Window, div,
    prelude::*, px, rgb,
};

use super::{Page, Shell, drill::Drill, style::*};
use crate::{
    audio::{self, LESSON_RATE, Speech},
    drill,
    score::{Report, split_words},
    sound::{Playback, Recording},
    spelling,
    store::Lesson,
    tr,
};

/// A finished attempt, ready to draw.
pub struct Take {
    pub report: Report,
    pub samples: Arc<Vec<f32>>,
}

pub enum Phase {
    Idle,
    /// Playing the original; `then_record` when it is the learner's turn next.
    Listen {
        playback: Playback,
        then_record: bool,
    },
    Record(Recording),
    Scoring,
    /// Playing the learner's own recording.
    Mine(Playback),
}

pub struct Practice {
    pub lesson: Lesson,
    pub index: usize,
    pub clip: Arc<Vec<f32>>,
    /// Where each word of the original starts and ends, in seconds.
    pub timing: Vec<(f64, f64)>,
    pub take: Option<Take>,
    /// Overall score of the attempt before this one.
    pub previous: Option<f64>,
    pub phase: Phase,
    /// Practising one word instead of the whole sentence.
    pub only: Option<usize>,
    pub slow: bool,
    pub repeat: bool,
    pub message: Option<String>,
    pub ticking: Option<Task<()>>,
    /// When this sentence came up, and whether from the right.
    shown: Instant,
    pub(super) forward: bool,
    /// When a fresh result arrived; `None` for one read back from disk.
    scored: Option<Instant>,
    /// Set when practising one sound across lessons.
    pub drill: Option<Drill>,
}

/// Seconds until a new sentence, and a new result, have settled.
const ENTRANCE: f32 = 0.8;
const REVEAL: f32 = 1.6;

impl Practice {
    pub fn new(lesson: Lesson, index: usize) -> Self {
        Self {
            lesson,
            index,
            clip: Arc::default(),
            timing: Vec::new(),
            take: None,
            previous: None,
            phase: Phase::Idle,
            only: None,
            slow: false,
            repeat: false,
            message: None,
            ticking: None,
            shown: Instant::now(),
            forward: true,
            scored: None,
            drill: None,
        }
    }

    /// Place and number of sentences, in the lesson or in the set for one sound.
    pub fn place(&self) -> (usize, usize) {
        match &self.drill {
            Some(drill) => (drill.at, drill.set.len()),
            None => (self.index, self.count()),
        }
    }

    pub fn text(&self) -> &str {
        self.lesson
            .sentences
            .as_ref()
            .and_then(|s| s.get(self.index))
            .map_or("", |s| s.text.as_str())
    }

    fn count(&self) -> usize {
        self.lesson.sentences.as_ref().map_or(0, Vec::len)
    }

    fn seconds(&self) -> f64 {
        self.clip.len() as f64 / LESSON_RATE as f64
    }

    /// Seconds of the original to play: everything, or one word with a little air around it.
    fn range(&self) -> (f64, f64) {
        match self.only.and_then(|w| self.timing.get(w)) {
            Some((start, end)) => ((start - 0.06).max(0.), (end + 0.10).min(self.seconds())),
            None => (0., self.seconds()),
        }
    }

    fn phase_is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    pub fn busy(&self) -> bool {
        !self.phase_is_idle()
    }

    fn animating(&self) -> bool {
        ease(self.shown, 0., ENTRANCE) < 1. || self.scored.is_some_and(|s| ease(s, 0., REVEAL) < 1.)
    }

    /// A step of the result's entrance; 1 when there is nothing to animate.
    fn reveal(&self, delay: f32, length: f32) -> f32 {
        self.scored.map_or(1., |s| ease(s, delay, length))
    }

    /// Position of the playhead within the original, in seconds.
    fn playhead(&self) -> Option<f64> {
        let (start, end) = self.range();
        match &self.phase {
            Phase::Listen { playback, .. } => Some(start + playback.progress() * (end - start)),
            _ => None,
        }
    }
}

/// Spread words over a clip by their number of letters, until the model knows better.
pub fn guess_timing(text: &str, seconds: f64) -> Vec<(f64, f64)> {
    let words = split_words(text);
    let total: usize = words.iter().map(|w| w.len() + 1).sum();
    let mut at = 0.;
    words
        .iter()
        .map(|w| {
            let start = at;
            at += seconds * (w.len() + 1) as f64 / total.max(1) as f64;
            (start, at)
        })
        .collect()
}

/// Column edges in pixels and the matching times in each recording.
struct Columns {
    x: Vec<f32>,
    original: Vec<f64>,
    mine: Vec<f64>,
}

fn columns(
    timing: &[(f64, f64)],
    total: f64,
    take: Option<&Take>,
    need: &[f32],
    width: f32,
) -> Columns {
    let cuts = |words: &[(f64, f64)], total: f64| -> Vec<f64> {
        let mut edges = vec![0.];
        edges.extend(words.windows(2).map(|w| (w[0].1 + w[1].0) / 2.));
        edges.push(total);
        // A word that was not found must not make time run backwards.
        for i in 1..edges.len() {
            edges[i] = edges[i].max(edges[i - 1]).min(total);
        }
        edges
    };
    let original = cuts(timing, total);
    let wanted: f32 = need.iter().sum();
    let squeeze = (width / wanted.max(1.)).min(1.);
    let spare = (width - wanted).max(0.);
    let mut x = vec![0.];
    for (i, need) in need.iter().enumerate() {
        let share = (original[i + 1] - original[i]) / total.max(1e-6);
        x.push(x[i] + need * squeeze + spare * share as f32);
    }
    let mine = match take {
        Some(take) => {
            let words: Vec<(f64, f64)> =
                take.report.words.iter().map(|w| (w.start, w.end)).collect();
            let seconds = take.samples.len() as f64 / LESSON_RATE as f64;
            // Leave out the silence before and after speaking.
            let mut edges = cuts(&words, seconds);
            if let (Some(first), Some(last)) = (words.first(), words.last()) {
                edges[0] = (first.0 - 0.12).max(0.);
                let n = edges.len() - 1;
                edges[n] = (last.1 + 0.2).min(seconds).max(edges[n - 1]);
            }
            edges
        }
        None => Vec::new(),
    };
    Columns { x, original, mine }
}

/// Loudness bars for one lane, with the word each bar belongs to.
fn lane(samples: &[f32], edges: &[f64], x: &[f32]) -> Vec<(f32, f32, f64, usize)> {
    const PITCH: f32 = 6.1;
    let mut bars = Vec::new();
    let width = x.last().copied().unwrap_or(0.);
    let mut word = 0;
    for i in 0..(width / PITCH) as usize {
        let left = i as f32 * PITCH;
        while word + 2 < x.len() && left >= x[word + 1] {
            word += 1;
        }
        let time = |x_at: f32| {
            let share = ((x_at - x[word]) / (x[word + 1] - x[word]).max(0.1)).clamp(0., 1.);
            edges[word] + (edges[word + 1] - edges[word]) * share as f64
        };
        let (from, to) = (time(left), time(left + PITCH));
        let index = |t: f64| ((t * LESSON_RATE as f64) as usize).min(samples.len());
        let level = audio::level(&samples[index(from)..index(to).max(index(from))]);
        bars.push((left, level, from, word));
    }
    let peak = bars.iter().map(|b| b.1).fold(1e-4, f32::max);
    for bar in &mut bars {
        // Square root keeps quiet consonants visible.
        bar.1 = (bar.1 / peak).sqrt();
    }
    bars
}

impl Shell {
    pub fn open_lesson(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(lesson) = self.lessons.iter().find(|l| l.id == id).cloned() else {
            return;
        };
        let count = lesson.sentences.as_ref().map_or(0, Vec::len);
        if count == 0 {
            return;
        }
        let index = lesson.position.min(count - 1);
        self.practice = Some(Practice::new(lesson, index));
        self.editing = None;
        self.mic_test = None;
        self.page = Page::Practice;
        self.refocus = true;
        self.show_sentence(index, cx);
    }

    pub fn show_sentence(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(p) = &mut self.practice else { return };
        if index >= p.count() {
            return;
        }
        p.phase = Phase::Idle;
        p.ticking = None;
        p.only = None;
        p.message = None;
        p.forward = index >= p.index;
        p.shown = Instant::now();
        p.scored = None;
        p.index = index;
        p.take = None;
        p.previous = None;
        let sentence = p.lesson.sentences.as_ref().map(|s| s[index].clone());
        let Some(sentence) = sentence else { return };
        let path = self.store.path(&p.lesson.audio);
        match audio::read_clip(&path, sentence.start, sentence.end) {
            Ok(clip) => p.clip = Arc::new(clip),
            Err(_) => {
                p.clip = Arc::default();
                p.message = Some(tr!("practice.no_audio").into());
            }
        }
        p.timing = guess_timing(&sentence.text, p.seconds());
        let lesson = p.lesson.id;
        if p.drill.is_none()
            && let Err(e) = self.store.set_position(lesson, index)
        {
            eprintln!("cannot save position: {e:#}");
        }
        if let Ok(mut attempts) = self.store.last_attempts(lesson, index) {
            if attempts.len() == 2 {
                p.previous = Some(attempts[1].report.overall());
            }
            if !attempts.is_empty() {
                let last = attempts.swap_remove(0);
                if let Ok(samples) = audio::read_clip(&self.store.path(&last.audio), 0., f64::MAX) {
                    p.take = Some(Take {
                        report: last.report,
                        samples: Arc::new(samples),
                    });
                }
            }
        }
        self.find_words(cx);
        self.tick(cx);
    }

    /// Ask the scoring model where each word of the original is.
    fn find_words(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.practice else { return };
        if !self.can_score || p.clip.is_empty() {
            return;
        }
        let key = (p.lesson.id, p.index);
        if let Some(timing) = self.timings.get(&key) {
            let timing = timing.clone();
            if let Some(p) = &mut self.practice {
                p.timing = timing;
            }
            return;
        }
        let (engine, clip, text) = (self.engine.clone(), p.clip.clone(), p.text().to_owned());
        cx.spawn(async move |this, cx| {
            // Do not analyse every sentence someone is only skipping past.
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let current = this.read_with(cx, |this, _| {
                this.practice
                    .as_ref()
                    .is_some_and(|p| (p.lesson.id, p.index) == key)
            });
            if !matches!(current, Ok(true)) {
                return;
            }
            let job = cx.background_spawn(async move { engine.score(&clip, &text) });
            let Ok(report) = job.await else { return };
            let _ = this.update(cx, |this, cx| {
                let timing: Vec<(f64, f64)> =
                    report.words.iter().map(|w| (w.start, w.end)).collect();
                if let Some(p) = &mut this.practice {
                    // The sentence may have been edited in the meantime.
                    let same = split_words(p.text()).len() == timing.len();
                    if (p.lesson.id, p.index) == key && same {
                        p.timing = timing.clone();
                        this.timings.insert(key, timing);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn play_original(&mut self, then_record: bool, cx: &mut Context<Self>) {
        let Some(p) = &mut self.practice else { return };
        if p.clip.is_empty() {
            return;
        }
        let (start, end) = p.range();
        let index = |t: f64| ((t * LESSON_RATE as f64) as usize).min(p.clip.len());
        let mut clip = p.clip[index(start)..index(end)].to_vec();
        if p.slow {
            clip = audio::stretch(&clip, LESSON_RATE, self.slow_speed);
        }
        p.message = None;
        match Playback::start(&clip, LESSON_RATE) {
            Ok(playback) => {
                p.phase = Phase::Listen {
                    playback,
                    then_record,
                };
                self.tick(cx);
            }
            Err(e) => self.fail(format!("{e:#}"), cx),
        }
    }

    pub fn play_mine(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.practice else { return };
        let Some(take) = &p.take else { return };
        p.only = None;
        p.message = None;
        match Playback::start(&take.samples, LESSON_RATE) {
            Ok(playback) => {
                p.phase = Phase::Mine(playback);
                self.tick(cx);
            }
            Err(e) => self.fail(format!("{e:#}"), cx),
        }
    }

    /// Pressing a key that is already down stops the sound.
    pub fn original_key(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.practice else { return };
        match p.phase {
            Phase::Record(_) | Phase::Scoring => {}
            Phase::Listen { .. } => self.stop(cx),
            Phase::Idle | Phase::Mine(_) => {
                p.only = None;
                self.play_original(false, cx);
            }
        }
    }

    pub fn mine_key(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.practice else { return };
        match p.phase {
            Phase::Record(_) | Phase::Scoring => {}
            Phase::Mine(_) => self.stop(cx),
            Phase::Idle | Phase::Listen { .. } => self.play_mine(cx),
        }
    }

    /// The red key: listen, then speak; or stop whatever is going on.
    pub fn main_key(&mut self, cx: &mut Context<Self>) {
        let can_score = self.can_score;
        if self.editing.is_some() {
            return;
        }
        let Some(p) = &mut self.practice else { return };
        match &p.phase {
            Phase::Idle => {
                if !can_score {
                    return self.go(Page::Settings, cx);
                }
                p.only = None;
                self.play_original(true, cx);
            }
            Phase::Record(_) => self.finish_recording(cx),
            Phase::Scoring => {}
            Phase::Listen { .. } | Phase::Mine(_) => self.stop(cx),
        }
    }

    pub fn practise_word(&mut self, word: usize, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.practice {
            p.only = Some(word);
            self.play_original(true, cx);
        }
    }

    pub fn play_word(&mut self, word: usize, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.practice {
            if matches!(p.phase, Phase::Record(_) | Phase::Scoring) {
                return;
            }
            p.only = Some(word);
            self.play_original(false, cx);
        }
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.practice {
            p.phase = Phase::Idle;
            p.only = None;
            p.ticking = None;
        }
        cx.notify();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.stop(cx);
        if let Some(p) = &mut self.practice {
            p.message = Some(message);
        }
    }

    fn start_recording(&mut self, cx: &mut Context<Self>) {
        match Recording::start() {
            Ok(recording) => {
                if let Some(p) = &mut self.practice {
                    p.phase = Phase::Record(recording);
                }
                self.tick(cx);
            }
            Err(e) => self.fail(tr!("practice.allow_mic", why = format!("{e:#}")), cx),
        }
    }

    /// Redraw while something moves, and step to the next phase when it ends.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                match this.update(cx, |this, cx| this.step(cx)) {
                    Ok(true) => {}
                    _ => break,
                }
            }
        });
        if let Some(p) = &mut self.practice {
            p.ticking = Some(task);
        }
        cx.notify();
    }

    /// Returns false when this ticker is no longer needed.
    fn step(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        let Some(p) = &self.practice else {
            return false;
        };
        match &p.phase {
            Phase::Listen {
                playback,
                then_record,
            } if playback.finished() => {
                if *then_record {
                    self.start_recording(cx);
                } else if p.repeat {
                    self.play_original(false, cx);
                } else {
                    self.stop(cx);
                }
                false
            }
            Phase::Mine(playback) if playback.finished() => {
                if p.repeat {
                    self.play_mine(cx);
                } else {
                    self.stop(cx);
                }
                false
            }
            Phase::Record(recording) => {
                let (start, end) = p.range();
                let expected = end - start;
                let samples = recording.samples();
                let seconds = samples.len() as f64 / recording.rate as f64;
                match audio::speech_state(&samples, recording.rate, expected) {
                    Speech::Waiting if seconds > 8. => {
                        self.fail(tr!("practice.silence").into(), cx);
                        false
                    }
                    Speech::Finished => {
                        self.finish_recording(cx);
                        false
                    }
                    _ if seconds > 29. => {
                        self.finish_recording(cx);
                        false
                    }
                    _ => true,
                }
            }
            Phase::Idle => p.animating(),
            _ => true,
        }
    }

    pub fn finish_recording(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.practice else { return };
        let Phase::Record(recording) = std::mem::replace(&mut p.phase, Phase::Scoring) else {
            return;
        };
        let samples = audio::resample(&recording.samples(), recording.rate, LESSON_RATE);
        drop(recording);
        p.ticking = None;
        if samples.len() < LESSON_RATE as usize / 3 {
            self.fail(tr!("practice.too_short").into(), cx);
            return;
        }
        let only = p.only;
        let text = match only {
            Some(word) => split_words(p.text()).swap_remove(word),
            None => p.text().to_owned(),
        };
        let key = (p.lesson.id, p.index);
        let goal_open = self.stats.today.count < self.goal;
        let samples = Arc::new(samples);
        let (engine, clip) = (self.engine.clone(), samples.clone());
        let said = text.clone();
        let job = cx.background_spawn(async move { engine.score(&clip, &text) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                let current = this.practice.as_ref().is_some_and(|p| {
                    (p.lesson.id, p.index) == key && matches!(p.phase, Phase::Scoring)
                });
                match result {
                    Ok(report) => {
                        this.take_result(key, only, &said, report, samples, current);
                        if current {
                            this.after_result(goal_open, cx);
                        }
                    }
                    Err(e) if current => this.fail(format!("{e:#}"), cx),
                    Err(_) => {}
                }
                if current {
                    this.tick(cx);
                }
                cx.notify();
            });
        })
        .detach();
        self.tick(cx);
    }

    fn take_result(
        &mut self,
        (lesson, index): (i64, usize),
        only: Option<usize>,
        text: &str,
        report: Report,
        samples: Arc<Vec<f32>>,
        current: bool,
    ) {
        if report.completeness == 0. {
            if let (true, Some(p)) = (current, &mut self.practice) {
                p.phase = Phase::Idle;
                p.only = None;
                p.message = Some(tr!("practice.unclear").into());
            }
            return;
        }
        if let Some(word) = only {
            // Show the better of the two; the sentence itself was not read again.
            if let (true, Some(p)) = (current, &mut self.practice) {
                p.phase = Phase::Idle;
                p.only = None;
                let fresh = report.words.into_iter().next();
                let old = p.take.as_mut().and_then(|t| t.report.words.get_mut(word));
                if let (Some(old), Some(fresh)) = (old, fresh) {
                    let score = fresh.score.unwrap_or(0.);
                    let name = fresh.text.trim_matches(|c: char| !c.is_alphanumeric());
                    p.message = Some(if fresh.weak_sound().is_none() {
                        tr!("practice.word_good", word = name, n = format!("{score:.0}"))
                    } else {
                        tr!("practice.word_bad", word = name, n = format!("{score:.0}"))
                    });
                    if score > old.score.unwrap_or(0.) {
                        old.score = fresh.score;
                        old.sounds = fresh.sounds;
                    }
                }
            }
            return;
        }
        let name = format!("attempts/{}.wav", chrono::Local::now().timestamp_micros());
        let saved = audio::save(&self.store.path(&name), &samples)
            .and_then(|()| self.store.add_attempt(lesson, index, text, &name, &report));
        if let Err(e) = saved {
            eprintln!("cannot save attempt: {e:#}");
        }
        if let (true, Some(p)) = (current, &mut self.practice) {
            p.previous = p.take.as_ref().map(|t| t.report.overall());
            p.take = Some(Take { report, samples });
            p.scored = Some(Instant::now());
            p.phase = Phase::Idle;
        }
        self.tidy(false);
        self.reload();
    }

    /// Say when a set or the day's goal has just been completed.
    fn after_result(&mut self, goal_open: bool, cx: &mut Context<Self>) {
        let goal_met = goal_open && self.stats.today.count >= self.goal;
        if goal_met {
            // Today's reminder is no longer needed.
            self.plan_reminders(cx);
        }
        let Some(p) = &self.practice else { return };
        let fresh = p.scored.is_some_and(|s| s.elapsed().as_secs() < 1);
        let report = p.take.as_ref().filter(|_| fresh).map(|t| t.report.clone());
        let done = report.and_then(|report| self.note_drill(&report));
        if done.is_some() {
            self.reload();
        }
        let message = done.or(goal_met.then(|| tr!("practice.goal_met").to_owned()));
        if let (Some(p), Some(message)) = (&mut self.practice, message) {
            p.message = Some(message);
        }
    }

    pub fn practice_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = &self.practice else {
            return div().into_any_element();
        };
        let editing = self.editing.as_ref();
        let width: f32 = (window.viewport_size().width - px(28. + 88. + 76.)).into();
        let words = split_words(p.text());
        // Everything on the page except the sentence has a fixed height.
        let height: f32 = (window.viewport_size().height - px(633.)).into();
        let size = type_size(&word_widths(&words, window), width + 76., height);
        let idle = !p.busy();
        let shown = p.take.as_ref().filter(|_| idle);
        let weak = shown.map_or(vec![], |t| t.report.weak_words());

        let panel = div()
            .flex_1()
            .min_h_0()
            .mx(px(14.))
            .rounded(px(14.))
            .bg(rgb(t().screen))
            .border_1()
            .border_color(rgb(t().rim))
            .pt(px(10.))
            .pb(px(12.))
            .px(px(43.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.position_bar(p, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(24.))
                    .map(|s| match editing {
                        Some(edit) => s.child(self.editor(edit)),
                        None => s
                            .child(self.sentence(p, &words, &weak, size, cx))
                            .child(self.lanes(p, &words, &weak, width)),
                    }),
            )
            .child(match editing {
                Some(_) => self.edit_buttons(p, cx),
                None => self.verdict(p, &weak, cx).into_any_element(),
            });

        let entity = cx.entity();
        let press = |f: fn(&mut Shell, &mut Context<Shell>)| -> Click {
            let entity = entity.clone();
            Box::new(move |_, _, cx| entity.update(cx, f))
        };
        let free = !matches!(p.phase, Phase::Record(_) | Phase::Scoring);
        let (place, count) = p.place();
        // While editing, the original can still be played, but nothing else.
        let steps = free && editing.is_none();
        let turn = p.shown.elapsed().as_secs_f32();
        let (main_face, main_label) = match &p.phase {
            Phase::Idle if p.take.is_some() => (Glyph::Microphone, tr!("control.again")),
            Phase::Idle => (Glyph::Microphone, tr!("control.record")),
            Phase::Record(_) => (Glyph::Stop, tr!("control.finish")),
            Phase::Scoring => (Glyph::Microphone, tr!("control.scoring")),
            _ => (Glyph::Stop, tr!("control.stop")),
        };
        let played = |playback: &Playback| Halo::Progress(playback.progress() as f32);
        let halos = match &p.phase {
            Phase::Idle => [Halo::None; 3],
            Phase::Listen { playback, .. } => [played(playback), Halo::None, Halo::None],
            Phase::Record(r) => [Halo::None, Halo::Voice(loudness(r)), Halo::None],
            Phase::Scoring => [Halo::None, Halo::Working(turn.fract()), Halo::None],
            Phase::Mine(playback) => [Halo::None, Halo::None, played(playback)],
        };
        let face = |g: Glyph, size: f32, on: bool| {
            let color = if on { t().accent_ink } else { t().ink };
            glyph(g, size, c(color)).into_any_element()
        };
        let control = |id, label: &'static str, shortcut, size, face, press| Control {
            id,
            label: label.into(),
            shortcut,
            face,
            size,
            main: false,
            on: false,
            enabled: true,
            halo: Halo::None,
            press,
        };
        let listening = matches!(p.phase, Phase::Listen { .. });
        let hearing_mine = matches!(p.phase, Phase::Mine(_));
        let play_or_stop = |g: Glyph, on: bool| if on { Glyph::Stop } else { g };
        let speed = div()
            .text_size(px(12.5))
            .font_weight(BOLD)
            .text_color(rgb(if p.slow { t().accent_ink } else { t().ink }))
            .child(format!("{}×", self.slow_speed))
            .into_any_element();
        let controls = [
            Control {
                on: p.slow,
                ..control(
                    "slow",
                    tr!("control.slow"),
                    "S",
                    46.,
                    speed,
                    press(|s, cx| s.toggle_slow(cx)),
                )
            },
            Control {
                enabled: steps && place > 0,
                ..control(
                    "previous",
                    tr!("control.previous"),
                    "←",
                    46.,
                    face(Glyph::PreviousTrack, 20., false),
                    press(|s, cx| s.move_sentence(false, cx)),
                )
            },
            Control {
                on: listening,
                enabled: free,
                halo: halos[0],
                ..control(
                    "original",
                    tr!("control.original"),
                    tr!("key.space"),
                    58.,
                    face(play_or_stop(Glyph::Play, listening), 24., listening),
                    press(|s, cx| s.original_key(cx)),
                )
            },
            Control {
                main: true,
                enabled: !matches!(p.phase, Phase::Scoring) && editing.is_none(),
                halo: halos[1],
                ..control(
                    "main",
                    main_label,
                    tr!("key.enter"),
                    74.,
                    glyph(main_face, 32., c(t().on_accent)).into_any_element(),
                    press(|s, cx| s.main_key(cx)),
                )
            },
            Control {
                on: hearing_mine,
                enabled: free && p.take.is_some(),
                halo: halos[2],
                ..control(
                    "mine",
                    tr!("control.mine"),
                    "M",
                    58.,
                    face(
                        play_or_stop(Glyph::Headphones, hearing_mine),
                        24.,
                        hearing_mine,
                    ),
                    press(|s, cx| s.mine_key(cx)),
                )
            },
            Control {
                enabled: steps && place + 1 < count,
                ..control(
                    "next",
                    tr!("control.next"),
                    "→",
                    46.,
                    face(Glyph::NextTrack, 20., false),
                    press(|s, cx| s.move_sentence(true, cx)),
                )
            },
            Control {
                on: p.repeat,
                ..control(
                    "loop",
                    tr!("control.loop"),
                    "L",
                    46.,
                    face(Glyph::Loop, 21., p.repeat),
                    press(|s, cx| s.toggle_repeat(cx)),
                )
            },
        ];
        let player = div()
            .flex_none()
            .h(px(132.))
            .pt(px(6.))
            .flex()
            .justify_center()
            .gap(px(14.))
            .children(controls);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(panel)
            .child(player)
            .into_any_element()
    }

    pub fn toggle_slow(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.practice {
            p.slow = !p.slow;
            cx.notify();
        }
    }

    pub fn toggle_repeat(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.practice {
            p.repeat = !p.repeat;
            cx.notify();
        }
    }

    pub fn move_sentence(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(p) = &self.practice else { return };
        if matches!(p.phase, Phase::Record(_) | Phase::Scoring) || self.editing.is_some() {
            return;
        }
        let at = p.place().0;
        let next = if forward { at + 1 } else { at.wrapping_sub(1) };
        if p.drill.is_some() {
            self.show_drill(next, cx);
        } else {
            self.show_sentence(next, cx);
        }
    }

    fn position_bar(&self, p: &Practice, cx: &mut Context<Self>) -> Div {
        let (place, count) = p.place();
        let title = match &p.drill {
            Some(drill) => tr!("drill.title", sound = drill.sound),
            None => p.lesson.title.clone(),
        };
        // Places in a set would no longer fit after a split or merge.
        let editable = p.drill.is_none() && !p.busy() && self.editing.is_none();
        // The bar moves on from the sentence before.
        let from = if p.forward { place } else { place + 2 } as f32;
        let at = from + ((place + 1) as f32 - from) * ease(p.shown, 0., 0.35);
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .text_size(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(BOLD)
                            .child(title),
                    )
                    .when(editable, |s| {
                        s.child(
                            self.text_button("edit", tr!("edit.open")).on_click(
                                cx.listener(|s, _, window, cx| s.start_editing(window, cx)),
                            ),
                        )
                    })
                    .child(note(tr!("lesson.place", n = place + 1, total = count))),
            )
            .child(meter(at / count.max(1) as f32, t().accent))
    }

    /// The sentence in large type. Clicking a word plays it.
    fn sentence(
        &self,
        p: &Practice,
        words: &[String],
        weak: &[usize],
        size: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let playhead = p.playhead();
        let entered = ease(p.shown, 0., 0.35);
        let side = if p.forward { 36. } else { -36. };
        let mut line = div()
            .relative()
            .left(px(side * (1. - entered)))
            .opacity(entered)
            .flex()
            .flex_wrap()
            .gap_x(px(size * 0.23))
            .font(reading_font(REGULAR))
            .text_size(px(size))
            .line_height(px(size * 1.2));
        for (i, word) in words.iter().enumerate() {
            let waiting = playhead.is_some_and(|t| {
                p.only.is_some_and(|only| only != i)
                    || p.timing.get(i).is_some_and(|(start, _)| t < *start)
            }) || (p.only.is_some_and(|only| only != i) && p.busy());
            // The word being said right now.
            let current = playhead.is_some_and(|head| {
                p.timing
                    .get(i)
                    .is_some_and(|(start, end)| (*start..*end).contains(&head))
            });
            let mut text = StyledText::new(word.clone());
            let target = p
                .drill
                .as_ref()
                .filter(|_| weak.is_empty())
                .and_then(|d| drill::letters(&self.lexicon, word, &d.sound));
            if let Some(range) = target {
                // The sound this set is about.
                let highlight = HighlightStyle {
                    color: Some(c(t().accent_ink)),
                    ..Default::default()
                };
                text = text.with_highlights([(range, highlight)]);
            }
            if let (true, Some(take)) = (weak.contains(&i), &p.take) {
                let score = &take.report.words[i];
                if let Some(sound) = score.weak_sound() {
                    let range = score.letters(sound);
                    text = text.with_highlights([(
                        range,
                        HighlightStyle {
                            color: Some(c(t().wrong)),
                            ..Default::default()
                        },
                    )]);
                }
            }
            line = line.child(
                div()
                    .id(("word", i))
                    .cursor_pointer()
                    .rounded(px(6.))
                    .hover(|s| s.bg(rgb(t().hover)))
                    .when(waiting, |s| s.text_color(rgb(t().faded)))
                    .when(current, |s| s.text_color(rgb(t().accent_ink)))
                    .on_click(cx.listener(move |s, _, _, cx| s.play_word(i, cx)))
                    .child(text),
            );
        }
        line
    }

    fn lanes(&self, p: &Practice, words: &[String], weak: &[usize], width: f32) -> Div {
        let idle = !p.busy();
        let phones: Vec<String> = words.iter().map(|w| self.phones(w)).collect();
        let need: Vec<f32> = phones
            .iter()
            .map(|p| 12. + 7.5 * p.chars().filter(|c| *c != 'ː').count() as f32)
            .collect();
        if p.timing.len() != words.len() || p.clip.is_empty() || words.is_empty() {
            return div().h(px(174.));
        }
        let take = p
            .take
            .as_ref()
            .filter(|t| t.report.words.len() == words.len());
        let cols = columns(&p.timing, p.seconds(), take, &need, width);

        let playhead = p.playhead();
        // Bars rise one after another when they are new, and swell around the playhead.
        let rise = |x: f32| ease(p.shown, 0.35 * x / width.max(1.), 0.4);
        let rise_mine = |x: f32| p.reveal(0.35 * x / width.max(1.), 0.4);
        let swell = |time: f64, head: Option<f64>| {
            head.map_or(1., |head| {
                0.82 + 0.4 * (-((time - head) / 0.09).powi(2)).exp() as f32
            })
        };
        let in_scope = |word: usize| p.only.is_none_or(|only| only == word);
        let original = lane(&p.clip, &cols.original, &cols.x)
            .into_iter()
            .map(|(x, h, t_, word)| {
                let on = in_scope(word) && playhead.is_none_or(|head| t_ <= head);
                let h = (h * rise(x) * swell(t_, playhead)).min(1.);
                (x, h, if on { t().accent } else { t().idle })
            })
            .collect();

        let mine: Vec<(f32, f32, u32)> = match (&p.phase, take) {
            (Phase::Record(recording), _) => {
                let samples = recording.samples();
                let (start, end) = p.range();
                live_bars(&samples, recording.rate, end - start, width)
            }
            (Phase::Scoring, _) => working_bars(p.shown.elapsed().as_secs_f32(), width),
            (_, None) => live_bars(&[], LESSON_RATE, 1., width),
            (phase, Some(take)) => {
                let head = match phase {
                    Phase::Mine(playback) => {
                        Some(playback.progress() * take.samples.len() as f64 / LESSON_RATE as f64)
                    }
                    _ => None,
                };
                lane(&take.samples, &cols.mine, &cols.x)
                    .into_iter()
                    .map(|(x, h, time, word)| {
                        let h = (h * rise(x).min(rise_mine(x)) * swell(time, head)).min(1.);
                        let color = if head.is_some_and(|head| time > head) {
                            t().idle
                        } else if idle && weak.contains(&word) {
                            t().wrong_bar
                        } else {
                            t().mine
                        };
                        (x, h, color)
                    })
                    .collect()
            }
        };

        let mut labels = div().relative().h(px(46.)).w_full();
        for (i, phones) in phones.iter().enumerate() {
            let scored = take.filter(|_| idle).map(|t| &t.report.words[i]);
            let bad = weak.contains(&i);
            let mut text = StyledText::new(phones.clone());
            if let (true, Some(word)) = (bad, scored) {
                // Take the label from the report: it may be another accepted pronunciation.
                let joined: String = word.sounds.iter().map(|s| s.sound.as_str()).collect();
                let weakest = word.weak_sound().unwrap_or(0);
                let start: usize = word.sounds[..weakest].iter().map(|s| s.sound.len()).sum();
                let end = start + word.sounds[weakest].sound.len();
                text = StyledText::new(joined).with_highlights([(
                    start..end,
                    HighlightStyle {
                        color: Some(c(t().wrong)),
                        font_weight: Some(BOLD),
                        ..Default::default()
                    },
                )]);
            }
            let score = match scored.map(|w| w.score) {
                Some(Some(score)) => {
                    let wait = 0.5 * i as f32 / words.len() as f32;
                    format!("{:.0}", score * p.reveal(0.2 + wait, 0.6) as f64)
                }
                // Not in the dictionary: shown, not judged.
                Some(None) => "–".into(),
                None => String::new(),
            };
            labels = labels.child(
                div()
                    .absolute()
                    .left(px(cols.x[i]))
                    .w(px(cols.x[i + 1] - cols.x[i]))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .h(px(23.))
                            .text_size(px(17.))
                            .line_height(px(23.))
                            .font_weight(BOLD)
                            .when(bad, |s| s.text_color(rgb(t().wrong)))
                            .child(score),
                    )
                    .child(
                        div()
                            .font_family(PHONETIC)
                            .text_size(px(15.))
                            .line_height(px(21.))
                            .whitespace_nowrap()
                            .text_color(rgb(t().mute))
                            .child(text),
                    ),
            );
        }

        let row = |name: &'static str, content: AnyElement| {
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .w(px(76.))
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(rgb(t().mute))
                        .child(name),
                )
                .child(div().flex_1().min_w_0().child(content))
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(row(
                tr!("lane.original"),
                waveform(original, 60.).into_any_element(),
            ))
            .child(row("", labels.into_any_element()))
            .child(row(
                tr!("lane.mine"),
                waveform(mine, 60.).into_any_element(),
            ))
    }

    /// What just happened and what to do next.
    fn verdict(&self, p: &Practice, weak: &[usize], cx: &mut Context<Self>) -> Div {
        let one = p.only.is_some();
        let (title, sub): (String, String) = match &p.phase {
            Phase::Listen {
                then_record: true, ..
            } => (
                tr!("practice.playing").into(),
                tr!("practice.then_record").into(),
            ),
            Phase::Listen { .. } => (tr!("practice.playing").into(), String::new()),
            Phase::Record(_) if one => (
                tr!("practice.say_word").into(),
                tr!("practice.auto_stop").into(),
            ),
            Phase::Record(_) => (
                tr!("practice.say_sentence").into(),
                tr!("practice.auto_stop").into(),
            ),
            Phase::Scoring => (tr!("practice.scoring").into(), String::new()),
            Phase::Mine(_) => (tr!("practice.playing_mine").into(), String::new()),
            Phase::Idle => match &p.take {
                None if !self.can_score => (
                    tr!("practice.no_model").into(),
                    tr!("practice.no_model_hint").into(),
                ),
                None => (
                    tr!("practice.ready").into(),
                    tr!("practice.press_enter").into(),
                ),
                Some(take) => {
                    let title = match weak.len() {
                        0 => tr!("practice.perfect").into(),
                        n => tr!("practice.weak", n = n),
                    };
                    let change = p
                        .previous
                        .map(|old| (take.report.overall() - old).round() as i64);
                    let sub = match change {
                        Some(n) if n > 0 => tr!("practice.up", n = n),
                        Some(n) if n < 0 => tr!("practice.down", n = -n),
                        Some(_) => tr!("practice.same").into(),
                        None if weak.is_empty() => tr!("practice.go_on").into(),
                        None => String::new(),
                    };
                    (title, sub)
                }
            },
        };
        let sub = match (&p.message, &p.phase) {
            (Some(message), Phase::Idle) => message.clone(),
            _ => sub,
        };
        let recording = matches!(p.phase, Phase::Record(_));
        let blink = 0.65 + 0.35 * (TAU * p.shown.elapsed().as_secs_f32() / 1.2).sin();
        let perfect = p.phase_is_idle() && p.take.is_some() && weak.is_empty();
        let mut left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .when(recording, |s| {
                        s.child(
                            div()
                                .size(px(12.))
                                .rounded_full()
                                .bg(rgb(t().accent))
                                .opacity(blink),
                        )
                    })
                    .when(perfect, |s| s.child(burst(p.reveal(0.5, 0.9))))
                    .child(heading(title))
                    .child(note(sub).text_size(px(15.))),
            );
        if let (false, true, Some(take)) = (p.busy(), !weak.is_empty(), &p.take) {
            let mut fixes = div().flex().gap(px(32.));
            for (n, &i) in weak.iter().take(2).enumerate() {
                let come = p.reveal(0.7 + 0.15 * n as f32, 0.4);
                let word = &take.report.words[i];
                let sound = word.weak_sound().unwrap_or(0);
                let label = word.sounds[sound].sound.clone();
                let plain = word
                    .text
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_owned();
                let letters = word.text[word.letters(sound)].to_lowercase();
                fixes = fixes.child(
                    div()
                        .relative()
                        .top(px(14. * (1. - come)))
                        .opacity(come)
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(sound_tile(&label, 48.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .line_height(px(22.))
                                        .font_weight(BOLD)
                                        .truncate()
                                        .child(tr!(
                                            "practice.letters",
                                            word = plain,
                                            letters = letters
                                        )),
                                )
                                .child(note(spelling::tip(&label)).line_clamp(2)),
                        )
                        .child(button(
                            ("fix", i),
                            tr!("practice.word_only"),
                            cx.listener(move |s, _, _, cx| s.practise_word(i, cx)),
                        )),
                );
            }
            left = left.child(fixes);
        }
        if p.take.is_none() && !p.busy() && !self.can_score {
            left = left.child(div().flex().child(button(
                "get-model",
                tr!("practice.install"),
                cx.listener(|s, _, _, cx| s.go(Page::Settings, cx)),
            )));
        }
        let scores = p
            .take
            .as_ref()
            .filter(|_| !p.busy())
            .map(|t| [t.report.accuracy, t.report.fluency, t.report.completeness]);
        div()
            .flex_none()
            .h(px(178.))
            .border_t_1()
            .border_color(rgb(t().line))
            .pt(px(12.))
            .flex()
            .items_center()
            .gap(px(40.))
            .child(left)
            .child(match scores {
                Some(scores) => radar(scores, p.reveal(0.2, 0.9)),
                None => div().w(px(220.)).flex_none(),
            })
    }
}

/// How wide each word is in the chosen font, in ems.
fn word_widths(words: &[String], window: &Window) -> Vec<f32> {
    const SIZE: f32 = 100.;
    words
        .iter()
        .map(|word| {
            let run = gpui::TextRun {
                len: word.len(),
                font: reading_font(REGULAR),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window
                .text_system()
                .shape_line(word.clone().into(), px(SIZE), &[run], None);
            f32::from(line.width) / SIZE
        })
        .collect()
}

/// The largest type that shows the whole sentence in the space there is.
fn type_size(words: &[f32], width: f32, height: f32) -> f32 {
    const SPACE: f32 = 0.23;
    let lines = |size: f32| {
        let (mut lines, mut x) = (1., 0.);
        for word in words {
            let w = word * size;
            if x > 0. && x + w > width {
                lines += 1.;
                x = 0.;
            }
            x += w + SPACE * size;
        }
        lines
    };
    [57., 50., 44., 38., 33., 29., 26., 23., 20.]
        .into_iter()
        .find(|&size| lines(size) * size * 1.2 <= height)
        .unwrap_or(18.)
}

/// How loud the last tenth of a second was, 0 to 1.
pub(super) fn loudness(recording: &Recording) -> f32 {
    let samples = recording.samples();
    let tail = samples.len().saturating_sub(recording.rate as usize / 10);
    (audio::level(&samples[tail..]) / 0.18).sqrt().min(1.)
}

/// A wave that runs along the lane while the recording is being judged.
fn working_bars(time: f32, width: f32) -> Vec<(f32, f32, u32)> {
    const PITCH: f32 = 6.1;
    (0..(width / PITCH) as usize)
        .map(|i| {
            let x = i as f32 * PITCH;
            let wave = (TAU * (x / 420. - time * 0.9)).sin().max(0.);
            let ripple = 0.75 + 0.25 * (x / 17.).sin();
            let color = if wave > 0.05 { t().accent } else { t().idle };
            (x, 0.62 * wave * wave * ripple, color)
        })
        .collect()
}

/// A tick with sparks flying off it, for a sentence without mistakes.
fn burst(k: f32) -> impl IntoElement {
    let sparks = gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if k <= 0. || k >= 1. {
                return;
            }
            for i in 0..12 {
                let turn = TAU * i as f32 / 12.;
                let far = if i % 2 == 0 { 34. } else { 24. };
                let reach = 10. + far * k;
                let r = 3.2 * (1. - k);
                let at =
                    bounds.center() + gpui::point(px(reach * turn.cos()), px(reach * turn.sin()));
                let color = if i % 3 == 0 {
                    t().accent_ink
                } else {
                    t().accent
                };
                window.paint_quad(
                    gpui::fill(
                        gpui::Bounds::centered_at(at, gpui::size(px(2. * r), px(2. * r))),
                        c(color),
                    )
                    .corner_radii(px(r)),
                );
            }
        },
    )
    .absolute()
    .size_full();
    // Grows a little past its size, then settles.
    let size = 24. * (k * 3.).min(1.) * (1. + 0.25 * (TAU * (k * 1.5).min(0.5)).sin());
    div()
        .relative()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(sparks)
        .child(glyph(Glyph::Check, size, c(t().accent)))
}

/// While recording there are no word positions yet, so time simply runs from left to right.
fn live_bars(samples: &[f32], rate: u32, expected: f64, width: f32) -> Vec<(f32, f32, u32)> {
    const PITCH: f32 = 6.1;
    let count = (width / PITCH) as usize;
    let seconds = samples.len() as f64 / rate as f64;
    let span = (expected * 1.5).max(1.5).max(seconds);
    let filled = (count as f64 * seconds / span) as usize;
    let levels = audio::bars(samples, filled.max(1));
    (0..count)
        .map(|i| {
            let x = i as f32 * PITCH;
            match levels.get(i).filter(|_| i < filled) {
                Some(level) => (x, (level / 0.18).sqrt().min(1.), t().mine),
                None => (x, 0., t().idle),
            }
        })
        .collect()
}

pub fn sound_tile(sound: &str, size: f32) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .rounded(px(12.))
        .bg(rgb(t().wrong_soft))
        .text_color(rgb(t().wrong))
        .font_family(PHONETIC)
        .font_weight(BOLD)
        .text_size(px(size * 0.46))
        .flex()
        .items_center()
        .justify_center()
        .child(sound.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fill_the_width_and_never_run_backwards() {
        let timing = [(0.1, 0.4), (0.5, 0.55), (0.6, 1.8)];
        let cols = columns(&timing, 2., None, &[40., 40., 40.], 600.);
        assert_eq!(cols.x.len(), 4);
        assert!((cols.x[3] - 600.).abs() < 0.01);
        assert!(cols.x.windows(2).all(|w| w[1] - w[0] >= 40.));
        // Far too many words: squeeze rather than overflow.
        let cols = columns(&timing, 2., None, &[400.; 3], 600.);
        assert!((cols.x[3] - 600.).abs() < 0.01);
        // A word the model could not place.
        let cols = columns(
            &[(0.1, 0.4), (0., 0.), (0.6, 1.8)],
            2.,
            None,
            &[40.; 3],
            600.,
        );
        assert!(cols.original.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(lane(&vec![0.1; 48_000], &cols.original, &cols.x).len(), 98);
    }

    #[test]
    fn long_sentences_get_smaller_type() {
        let words = |n: usize| vec![3.3; n];
        assert_eq!(type_size(&words(5), 1160., 170.), 57.);
        assert_eq!(type_size(&words(10), 1160., 170.), 57.);
        assert!(type_size(&words(24), 1160., 170.) < 45.);
        assert!(type_size(&words(24), 920., 110.) >= 23.);
    }

    #[test]
    fn guessed_words_cover_the_clip() {
        let timing = guess_timing("I think so.", 3.);
        assert_eq!(timing.len(), 3);
        assert!((timing[2].1 - 3.).abs() < 1e-9);
    }
}
