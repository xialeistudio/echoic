//! Reading, resampling, stretching and measuring sound.

use std::{f64::consts::PI, fs::File, io::BufWriter, path::Path};

use anyhow::{Context, Result, bail};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as DecodeError,
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
};

use crate::tr;

/// What both speech models expect.
pub const MODEL_RATE: u32 = 16_000;
/// How lessons are stored: enough for every sound in speech, a third of the size of CD audio.
pub const LESSON_RATE: u32 = 24_000;

/// Hann-windowed sinc resampling with the same parameters as `torchaudio.functional.resample`,
/// so scores stay comparable. Works on a stream, so long lessons need little memory.
pub struct Resampler {
    kernels: Vec<Vec<f32>>,
    orig: usize,
    half: usize,
    buffer: Vec<f32>,
    received: usize,
    produced: usize,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        const WIDTH: f64 = 6.0;
        const ROLLOFF: f64 = 0.99;
        let g = gcd(from, to);
        let (orig, new) = ((from / g) as usize, (to / g) as usize);
        let base = orig.min(new) as f64 * ROLLOFF;
        let half = (WIDTH * orig as f64 / base).ceil() as usize;
        let kernel = |phase: usize| {
            (-(half as i64)..(half + orig) as i64)
                .map(|i| {
                    let t = (i as f64 / orig as f64 - phase as f64 / new as f64) * base;
                    let t = t.clamp(-WIDTH, WIDTH);
                    let window = (t * PI / WIDTH / 2.0).cos().powi(2);
                    let sinc = if t == 0.0 {
                        1.0
                    } else {
                        (t * PI).sin() / (t * PI)
                    };
                    (sinc * window * base / orig as f64) as f32
                })
                .collect()
        };
        Self {
            kernels: (0..new).map(kernel).collect(),
            orig,
            half,
            buffer: vec![0.0; half],
            received: 0,
            produced: 0,
        }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.received += input.len();
        self.buffer.extend_from_slice(input);
        self.drain(out);
    }

    /// Append what is still inside, up to the exact length. Call once, after the last `push`.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let total = (self.received * self.kernels.len()).div_ceil(self.orig);
        let end = out.len() + total.saturating_sub(self.produced);
        self.buffer
            .extend(std::iter::repeat_n(0.0, self.half + 2 * self.orig));
        self.drain(out);
        out.truncate(end);
    }

    fn drain(&mut self, out: &mut Vec<f32>) {
        let need = 2 * self.half + self.orig;
        let mut start = 0;
        while start + need <= self.buffer.len() {
            let window = &self.buffer[start..start + need];
            for kernel in &self.kernels {
                out.push(kernel.iter().zip(window).map(|(k, s)| k * s).sum());
            }
            self.produced += self.kernels.len();
            start += self.orig;
        }
        self.buffer.drain(..start);
    }
}

pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return input.to_vec();
    }
    let mut out = Vec::new();
    let mut resampler = Resampler::new(from, to);
    resampler.push(input, &mut out);
    resampler.finish(&mut out);
    out
}

/// Real recordings need small tables; an odd rate in a broken file could ask for gigabytes.
fn can_resample(from: u32, to: u32) -> bool {
    // A very low rate would turn a small file into an enormous lesson.
    if !(4_000..=768_000).contains(&from) {
        return false;
    }
    let g = gcd(from, to);
    let (orig, new) = ((from / g) as u64, (to / g) as u64);
    // Every table also reaches about six periods of the lower rate to both sides.
    new * (orig + 13 * orig.div_ceil(new).max(1)) <= 16 << 20
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Convert any supported audio or video file to a mono WAV lesson. Returns its length in seconds.
pub fn import(source: &Path, dest: &Path) -> Result<f64> {
    let stream = MediaSourceStream::new(Box::new(File::open(source)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = source.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .context(tr!("error.not_audio"))?;
    let track = format
        .default_track(TrackType::Audio)
        .context(tr!("error.no_audio"))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .context(tr!("error.no_audio"))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .context(tr!("error.codec"))?;
    let track_id = track.id;

    let mut writer = WavOut::create(dest)?;
    let mut resampler: Option<(u32, Resampler)> = None;
    let (mut interleaved, mut out) = (Vec::<f32>::new(), Vec::new());
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A cut-off download still holds a usable lesson.
            Err(DecodeError::IoError(_)) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(DecodeError::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let (rate, channels) = (decoded.spec().rate(), decoded.spec().channels().count());
        decoded.copy_to_vec_interleaved(&mut interleaved);
        let mono = to_mono(&interleaved, channels);
        out.clear();
        if resampler.is_none() && !can_resample(rate, LESSON_RATE) {
            bail!("{}", tr!("error.codec"));
        }
        let current =
            &mut resampler.get_or_insert_with(|| (rate, Resampler::new(rate, LESSON_RATE)));
        if current.0 != rate {
            bail!("{}", tr!("error.rate_changed"));
        }
        current.1.push(&mono, &mut out);
        writer.write(&out)?;
    }
    let Some((_, mut resampler)) = resampler else {
        bail!("{}", tr!("error.no_audio"));
    };
    out.clear();
    resampler.finish(&mut out);
    writer.write(&out)?;
    writer.close()
}

pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    interleaved
        .chunks_exact(channels.max(1))
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// The longest lesson, in samples: twelve hours, 2 GB on disk.
const LONGEST: u32 = 12 * 3600 * LESSON_RATE;

struct WavOut {
    writer: hound::WavWriter<BufWriter<File>>,
}

impl WavOut {
    fn create(path: &Path) -> Result<Self> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: LESSON_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let writer = hound::WavWriter::create(path, spec)
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok(Self { writer })
    }

    fn write(&mut self, samples: &[f32]) -> Result<()> {
        let length = self.writer.duration() as usize + samples.len();
        if length > LONGEST as usize {
            bail!("{}", tr!("error.lesson_too_long"));
        }
        for s in samples {
            self.writer
                .write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
        }
        Ok(())
    }

    fn close(self) -> Result<f64> {
        let seconds = self.writer.duration() as f64 / LESSON_RATE as f64;
        self.writer.finalize()?;
        Ok(seconds)
    }
}

/// Save mono samples that are already at `LESSON_RATE`.
pub fn save(path: &Path, samples: &[f32]) -> Result<()> {
    let mut out = WavOut::create(path)?;
    out.write(samples)?;
    out.close()?;
    Ok(())
}

/// Read seconds `start..end` of a stored lesson or recording.
pub fn read_clip(path: &Path, start: f64, end: f64) -> Result<Vec<f32>> {
    let mut reader =
        hound::WavReader::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let total = reader.duration();
    let at = |seconds: f64| ((seconds.max(0.0) * LESSON_RATE as f64) as u32).min(total);
    let (from, to) = (at(start), at(end));
    reader.seek(from)?;
    reader
        .samples::<i16>()
        .take(to.saturating_sub(from) as usize)
        .map(|s| Ok(s? as f32 / i16::MAX as f32))
        .collect()
}

/// Change speed without changing pitch (WSOLA). `speed` 0.75 makes speech a third longer.
pub fn stretch(input: &[f32], rate: u32, speed: f64) -> Vec<f32> {
    let frame = (rate as f64 * 0.030) as usize;
    let hop = frame / 2;
    let search = (rate as f64 * 0.008) as usize;
    if (speed - 1.0).abs() < 1e-3 || input.len() < 2 * frame + search {
        return input.to_vec();
    }
    let window: Vec<f32> = (0..frame)
        .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / frame as f64).cos()) as f32)
        .collect();
    let mut out = vec![0.0f32; (input.len() as f64 / speed) as usize + 2 * frame];
    // The very start has no earlier frame to overlap with.
    out[..hop].copy_from_slice(&input[..hop]);
    for i in 0..hop {
        out[i] *= 1.0 - window[i];
    }
    let (mut pos, mut written) = (0usize, 0usize);
    loop {
        for i in 0..frame {
            out[written + i] += input[pos + i] * window[i];
        }
        written += hop;
        // The natural continuation is what followed the last frame; find it near the ideal spot.
        let natural = pos + hop;
        let ideal = (written as f64 * speed) as usize;
        let last = input.len() - frame;
        if ideal > last || natural > last || written + frame > out.len() {
            break;
        }
        let from = ideal.saturating_sub(search);
        let to = (ideal + search).min(last);
        let target = &input[natural..natural + frame];
        pos = (from..=to)
            .step_by(2)
            .map(|p| {
                let candidate = &input[p..p + frame];
                let (mut dot, mut energy) = (0.0f32, 1e-6f32);
                for (a, b) in candidate.iter().zip(target).step_by(4) {
                    dot += a * b;
                    energy += a * a;
                }
                (p, dot / energy.sqrt())
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(ideal, |best| best.0);
    }
    out.truncate(written + hop);
    out
}

/// Loudness of `bars` equal slices.
pub fn bars(samples: &[f32], bars: usize) -> Vec<f32> {
    (0..bars)
        .map(|i| {
            let a = i * samples.len() / bars.max(1);
            let b = ((i + 1) * samples.len() / bars.max(1)).max(a);
            level(&samples[a..b])
        })
        .collect()
}

pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// The quietest moment between two times, in seconds.
pub fn quietest(samples: &[f32], rate: u32, from: f64, to: f64) -> f64 {
    let frame = rate as usize / 50;
    let total = samples.len() as f64 / rate as f64;
    let at = |s: f64| (s.clamp(0.0, total) * rate as f64) as usize;
    (at(from)..at(to))
        .step_by(frame / 2)
        .map(|i| (i, level(&samples[i..(i + 2 * frame).min(samples.len())])))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(from, |(i, _)| (i + frame) as f64 / rate as f64)
}

/// Watches a recording and decides when the speaker has finished.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Speech {
    Waiting,
    Speaking,
    Finished,
}

pub fn speech_state(samples: &[f32], rate: u32, expected: f64) -> Speech {
    let frame = rate as usize / 50;
    let levels: Vec<f32> = samples.chunks_exact(frame).map(level).collect();
    if levels.len() < 10 {
        return Speech::Waiting;
    }
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted[sorted.len() / 10];
    let peak = sorted[sorted.len() * 98 / 100];
    let threshold = (floor * 3.0).max(0.006).max(peak * 0.06);
    let loud = |w: &[f32]| w.iter().filter(|l| **l > threshold).count() >= 4;
    let Some(first) = levels.windows(6).position(loud) else {
        return Speech::Waiting;
    };
    let last = levels.windows(6).rposition(loud).unwrap_or(first) + 6;
    let spoken = (last - first) as f64 / 50.0;
    // Someone who stops early may only be thinking, so give them longer.
    let patience = if spoken > expected * 0.6 { 1.1 } else { 2.4 };
    if (levels.len() - last.min(levels.len())) as f64 / 50.0 > patience {
        Speech::Finished
    } else {
        Speech::Speaking
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, seconds: f64) -> Vec<f32> {
        (0..(rate as f64 * seconds) as usize)
            .map(|i| (2.0 * PI * 440.0 * i as f64 / rate as f64).sin() as f32)
            .collect()
    }

    #[test]
    fn a_tiny_file_cannot_become_an_enormous_lesson() {
        let dir = std::env::temp_dir().join(format!("echoic-slow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (rate, fine) in [(1, false), (8_000, true)] {
            let (source, dest) = (dir.join("in.wav"), dir.join("out.wav"));
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&source, spec).unwrap();
            (0..8_000).for_each(|_| writer.write_sample(0i16).unwrap());
            writer.finalize().unwrap();
            assert_eq!(import(&source, &dest).is_ok(), fine, "{rate}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_odd_sample_rates_are_refused() {
        for rate in [
            8_000, 11_025, 12_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000,
            176_400, 192_000,
        ] {
            assert!(can_resample(rate, LESSON_RATE), "{rate}");
        }
        for rate in [0, 1, 100, 191_999, 4_294_967_291] {
            assert!(!can_resample(rate, LESSON_RATE), "{rate}");
        }
    }

    #[test]
    fn resampling_keeps_length_and_tone() {
        for rate in [48_000, 44_100, 8_000] {
            let out = resample(&tone(rate, 1.0), rate, MODEL_RATE);
            assert_eq!(out.len(), 16_000);
            let expected = tone(MODEL_RATE, 1.0);
            let worst = (200..15_800)
                .map(|i| (out[i] - expected[i]).abs())
                .fold(0.0, f32::max);
            assert!(worst < 0.01, "{rate} Hz differs by {worst}");
        }
    }

    #[test]
    fn streaming_equals_one_shot() {
        let input = tone(44_100, 0.5);
        let whole = resample(&input, 44_100, LESSON_RATE);
        let mut parts = Resampler::new(44_100, LESSON_RATE);
        let mut out = Vec::new();
        for chunk in input.chunks(1152) {
            let mut piece = Vec::new();
            parts.push(chunk, &mut piece);
            out.extend(piece);
        }
        let mut piece = Vec::new();
        parts.finish(&mut piece);
        out.extend(piece);
        assert_eq!(whole, out);
    }

    #[test]
    fn stretching_keeps_pitch() {
        let input = tone(24_000, 1.0);
        let out = stretch(&input, 24_000, 0.75);
        let seconds = out.len() as f64 / 24_000.0;
        assert!((seconds - 4.0 / 3.0).abs() < 0.05, "{seconds}");
        let middle = &out[4_000..28_000];
        let crossings = middle
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count();
        assert!((436..=444).contains(&crossings), "{crossings} Hz");
        assert!(level(middle) > 0.6, "level {}", level(middle));
    }

    #[test]
    fn notices_when_speech_ends() {
        let rate = 16_000;
        let quiet = |s: f64| vec![0.001f32; (rate as f64 * s) as usize];
        let mut take = quiet(0.8);
        assert_eq!(speech_state(&take, rate, 2.0), Speech::Waiting);
        take.extend(tone(rate, 2.0).iter().map(|s| s * 0.3));
        assert_eq!(speech_state(&take, rate, 2.0), Speech::Speaking);
        take.extend(quiet(1.4));
        assert_eq!(speech_state(&take, rate, 2.0), Speech::Finished);
        // Half a sentence: keep listening.
        assert_eq!(speech_state(&take, rate, 6.0), Speech::Speaking);
    }

    #[test]
    fn clips_come_back_as_saved() {
        let path = std::env::temp_dir().join(format!("echoic-clip-{}.wav", std::process::id()));
        save(&path, &tone(LESSON_RATE, 2.0)).unwrap();
        let clip = read_clip(&path, 0.5, 1.5).unwrap();
        assert_eq!(clip.len(), LESSON_RATE as usize);
        assert!(read_clip(&path, 1.9, 9.0).unwrap().len() <= 2_400);
        std::fs::remove_file(path).unwrap();
    }
}
