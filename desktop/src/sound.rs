//! Playing and recording through the system's audio devices.

use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicUsize, Ordering},
};

use anyhow::{Context, Result, bail};
use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{
    audio::{resample, to_mono},
    tr,
};

/// The chosen microphone; empty means the system's default.
static MICROPHONE: RwLock<String> = RwLock::new(String::new());

pub fn choose_microphone(id: &str) {
    *MICROPHONE.write().unwrap_or_else(|e| e.into_inner()) = id.to_owned();
}

/// Every microphone, as id and name. May take a moment.
pub fn microphones() -> Vec<(String, String)> {
    let Ok(devices) = cpal::default_host().input_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| {
            Some((
                d.id().ok()?.to_string(),
                d.description().ok()?.name().into(),
            ))
        })
        .collect()
}

/// The chosen microphone, or the default one while that is not plugged in.
fn microphone() -> Option<cpal::Device> {
    let host = cpal::default_host();
    let chosen = MICROPHONE.read().unwrap_or_else(|e| e.into_inner()).clone();
    chosen
        .parse()
        .ok()
        .and_then(|id| host.device_by_id(&id))
        .or_else(|| host.default_input_device())
}

/// A clip being played. Dropping it stops the sound.
pub struct Playback {
    /// `None` in tests, where sound "plays" in real time but silently.
    _stream: Option<Stream>,
    started: std::time::Instant,
    played: Arc<AtomicUsize>,
    len: usize,
    rate: u32,
}

impl Playback {
    pub fn start(samples: &[f32], rate: u32) -> Result<Self> {
        let started = std::time::Instant::now();
        if std::env::var_os("ECHOIC_FAKE_MIC").is_some() {
            return Ok(Self {
                _stream: None,
                started,
                played: Arc::default(),
                len: samples.len(),
                rate,
            });
        }
        let device = cpal::default_host()
            .default_output_device()
            .context(tr!("error.no_speaker"))?;
        let supported = device.default_output_config()?;
        let config: StreamConfig = supported.into();
        let clip: Arc<[f32]> = resample(samples, rate, config.sample_rate).into();
        let played = Arc::new(AtomicUsize::new(0));
        let len = clip.len();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => output::<f32>(&device, config, clip, played.clone()),
            SampleFormat::I16 => output::<i16>(&device, config, clip, played.clone()),
            SampleFormat::I32 => output::<i32>(&device, config, clip, played.clone()),
            other => bail!("{}", tr!("error.speaker_format", name = other)),
        }?;
        stream.play()?;
        Ok(Self {
            _stream: Some(stream),
            started,
            played,
            len,
            rate: config.sample_rate,
        })
    }

    fn position(&self) -> usize {
        match self._stream {
            Some(_) => self.played.load(Ordering::Relaxed),
            None => (self.started.elapsed().as_secs_f64() * self.rate as f64) as usize,
        }
    }

    /// 0 at the start, 1 at the end.
    pub fn progress(&self) -> f64 {
        (self.position() as f64 / self.len.max(1) as f64).min(1.0)
    }

    /// True once the last sample has had time to leave the device's own buffer.
    pub fn finished(&self) -> bool {
        self.position() > self.len + self.rate as usize / 8
    }
}

fn output<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    clip: Arc<[f32]>,
    played: Arc<AtomicUsize>,
) -> Result<Stream> {
    let channels = config.channels as usize;
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            let start = played.fetch_add(data.len() / channels, Ordering::Relaxed);
            for (i, frame) in data.chunks_mut(channels).enumerate() {
                let value = clip.get(start + i).copied().unwrap_or(0.0);
                frame.fill(T::from_sample_(value));
            }
        },
        |e| eprintln!("playback: {e}"),
        None,
    )?;
    Ok(stream)
}

/// A recording in progress. Dropping it releases the microphone.
pub struct Recording {
    _stream: Option<Stream>,
    samples: Arc<Mutex<Vec<f32>>>,
    pub rate: u32,
    /// Stands in for the microphone in tests: played back in real time.
    script: Option<(Vec<f32>, std::time::Instant)>,
}

impl Recording {
    pub fn start() -> Result<Self> {
        if let Some(path) = std::env::var_os("ECHOIC_FAKE_MIC") {
            let clip = crate::audio::read_clip(path.as_ref(), 0.0, f64::MAX)?;
            return Ok(Self::scripted(clip, crate::audio::LESSON_RATE));
        }
        let device = microphone().context(tr!("error.no_mic"))?;
        let supported = device.default_input_config().context(tr!("error.mic"))?;
        let config: StreamConfig = supported.into();
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => input::<f32>(&device, config, samples.clone()),
            SampleFormat::I16 => input::<i16>(&device, config, samples.clone()),
            SampleFormat::I32 => input::<i32>(&device, config, samples.clone()),
            other => bail!("{}", tr!("error.mic_format", name = other)),
        }?;
        stream.play()?;
        Ok(Self {
            _stream: Some(stream),
            samples,
            rate: config.sample_rate,
            script: None,
        })
    }

    pub fn scripted(clip: Vec<f32>, rate: u32) -> Self {
        Self {
            _stream: None,
            samples: Arc::default(),
            rate,
            script: Some((clip, std::time::Instant::now())),
        }
    }

    pub fn samples(&self) -> Vec<f32> {
        if let Some((clip, started)) = &self.script {
            let n = (started.elapsed().as_secs_f64() * self.rate as f64) as usize;
            let mut heard = clip[..n.min(clip.len())].to_vec();
            heard.resize(n, 0.0);
            return heard;
        }
        self.samples
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

fn input<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    samples: Arc<Mutex<Vec<f32>>>,
) -> Result<Stream>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let floats: Vec<f32> = data.iter().map(|s| f32::from_sample_(*s)).collect();
            samples
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(to_mono(&floats, channels));
        },
        |e| eprintln!("recording: {e}"),
        None,
    )?;
    Ok(stream)
}
