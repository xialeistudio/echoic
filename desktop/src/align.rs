//! CTC forced alignment, following `torchaudio.functional.forced_align` + `merge_tokens`.

/// One aligned token: frames `start..end` and the mean log-probability over them.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub score: f32,
}

/// Align `targets` to `log_probs` (row-major `[frames, classes]`).
///
/// Returns one span per target, or `None` when the audio is too short to hold them all.
pub fn forced_align(
    log_probs: &[f32],
    classes: usize,
    targets: &[usize],
    blank: usize,
) -> Option<Vec<Span>> {
    let frames = log_probs.len() / classes;
    let repeats = targets.windows(2).filter(|w| w[0] == w[1]).count();
    if targets.is_empty() || frames < targets.len() + repeats {
        return None;
    }

    // States alternate blank, target 0, blank, target 1, ..., blank.
    let states = 2 * targets.len() + 1;
    let label = |s: usize| if s % 2 == 0 { blank } else { targets[s / 2] };
    let prob = |t: usize, s: usize| log_probs[t * classes + label(s)];

    let mut prev = vec![f32::NEG_INFINITY; states];
    let mut cur = prev.clone();
    prev[0] = prob(0, 0);
    prev[1] = prob(0, 1);
    let mut back = vec![0u8; frames * states];
    for t in 1..frames {
        for s in 0..states {
            let stay = prev[s];
            let step = if s >= 1 {
                prev[s - 1]
            } else {
                f32::NEG_INFINITY
            };
            // Skipping a blank is only legal between two different targets.
            let skip = if s % 2 == 1 && s >= 3 && targets[s / 2] != targets[s / 2 - 1] {
                prev[s - 2]
            } else {
                f32::NEG_INFINITY
            };
            let (best, from) = if skip > step && skip > stay {
                (skip, 2)
            } else if step > stay && step > skip {
                (step, 1)
            } else {
                (stay, 0)
            };
            cur[s] = best + prob(t, s);
            back[t * states + s] = from;
        }
        std::mem::swap(&mut prev, &mut cur);
    }

    let mut state = if prev[states - 1] > prev[states - 2] {
        states - 1
    } else {
        states - 2
    };
    let mut spans = vec![
        Span {
            start: 0,
            end: 0,
            score: 0.0
        };
        targets.len()
    ];
    for t in (0..frames).rev() {
        if state % 2 == 1 {
            let span = &mut spans[state / 2];
            if span.end == 0 {
                span.end = t + 1;
            }
            span.start = t;
            span.score += prob(t, state);
        }
        state -= back[t * states + state] as usize;
    }
    for span in &mut spans {
        span.score /= (span.end - span.start) as f32;
    }
    Some(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames where class `path[t]` has probability 0.9 and the rest share 0.1.
    fn frames(path: &[usize], classes: usize) -> Vec<f32> {
        path.iter()
            .flat_map(|&p| {
                (0..classes).map(move |c| {
                    if c == p {
                        0.9f32
                    } else {
                        0.1 / (classes - 1) as f32
                    }
                    .ln()
                })
            })
            .collect()
    }

    #[test]
    fn finds_token_positions() {
        let spans = forced_align(&frames(&[0, 1, 1, 0, 2, 0], 3), 3, &[1, 2], 0).unwrap();
        assert_eq!((spans[0].start, spans[0].end), (1, 3));
        assert_eq!((spans[1].start, spans[1].end), (4, 5));
        assert!((spans[0].score.exp() - 0.9).abs() < 1e-4);
    }

    #[test]
    fn repeated_targets_are_split_by_a_blank() {
        let spans = forced_align(&frames(&[1, 0, 1], 2), 2, &[1, 1], 0).unwrap();
        assert_eq!((spans[0].start, spans[1].start), (0, 2));
        assert!(forced_align(&frames(&[1, 1], 2), 2, &[1, 1], 0).is_none());
    }

    #[test]
    fn missing_sound_scores_low() {
        let spans = forced_align(&frames(&[1, 0, 0, 0], 3), 3, &[1, 2], 0).unwrap();
        assert!(spans[0].score.exp() > 0.8);
        assert!(spans[1].score.exp() < 0.1);
    }
}
