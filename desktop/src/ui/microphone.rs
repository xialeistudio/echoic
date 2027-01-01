//! Is the microphone working, and is it loud enough?

use std::time::Duration;

use gpui::{Context, Div, Task, div, prelude::*, px, rgb};

use super::{Shell, practice::loudness, style::*};
use crate::{audio, sound::Recording, tr};

/// A test ends by itself, so the microphone never stays open unnoticed.
const LONGEST: f64 = 20.;
/// Below this a voice is hard to score; below a quarter of it there is no voice.
const LOUD: f32 = 0.02;

pub struct MicTest {
    recording: Recording,
    _ticking: Task<()>,
}

impl Shell {
    pub fn test_microphone(&mut self, cx: &mut Context<Self>) {
        if self.mic_test.take().is_some() {
            return cx.notify();
        }
        self.mic_peak = Some(0.);
        self.mic_error = None;
        let recording = match Recording::start() {
            Ok(recording) => recording,
            Err(e) => {
                self.mic_error = Some(tr!("practice.allow_mic", why = format!("{e:#}")));
                return cx.notify();
            }
        };
        let ticking = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if !matches!(this.update(cx, |s, cx| s.hear(cx)), Ok(true)) {
                    break;
                }
            }
        });
        self.mic_test = Some(MicTest {
            recording,
            _ticking: ticking,
        });
        cx.notify();
    }

    fn hear(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        let Some(test) = &self.mic_test else {
            return false;
        };
        let samples = test.recording.samples();
        let rate = test.recording.rate as usize;
        // Opening a microphone often clicks.
        let from = samples.len().saturating_sub(rate / 4).max(rate / 5);
        let level = samples.get(from..).map_or(0., audio::level);
        self.mic_peak = Some(self.mic_peak.unwrap_or(0.).max(level));
        if samples.len() as f64 > LONGEST * rate as f64 {
            self.mic_test = None;
        }
        self.mic_test.is_some()
    }

    /// The result so far, a level meter and the button.
    pub(super) fn microphone_test(&self, cx: &mut Context<Self>) -> Div {
        let running = self.mic_test.as_ref();
        let (text, good) = match self.mic_peak {
            _ if self.mic_error.is_some() => (self.mic_error.as_deref().unwrap_or(""), false),
            None => ("", false),
            Some(peak) if peak >= LOUD => (tr!("mic.good"), true),
            Some(peak) if peak >= LOUD / 4. => (tr!("mic.quiet"), false),
            Some(_) if running.is_some() => (tr!("mic.speak"), false),
            Some(_) => (tr!("practice.silence"), false),
        };
        let failed = running.is_none() && !good;
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .when(good, |s| s.child(glyph(Glyph::Check, 18., c(t().accent))))
            .child(
                note(text.to_owned())
                    .max_w(px(300.))
                    .when(failed, |s| s.text_color(rgb(t().wrong))),
            )
            .when_some(running, |s, test| {
                let level = loudness(&test.recording);
                s.child(div().w(px(120.)).child(meter(level, t().accent).h(px(6.))))
            })
            .child(button(
                "test-microphone",
                if running.is_some() {
                    tr!("mic.stop")
                } else {
                    tr!("mic.test")
                },
                cx.listener(|s, _, _, cx| s.test_microphone(cx)),
            ))
    }
}
