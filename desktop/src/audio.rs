//! Microphone capture and small audio helpers.

use std::path::Path;
use std::sync::mpsc::Sender;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::recognition::SAMPLE_RATE;

/// Captures mono 16 kHz f32 audio through CPAL.
///
/// CPAL uses CoreAudio, WASAPI, ALSA, JACK, PulseAudio or PipeWire depending on
/// the platform and enabled features. The default input device usually runs at
/// 44.1/48 kHz stereo in i16 or f32, so the callback averages channels and
/// linearly resamples to the 16 kHz mono stream TinyASR expects.
pub struct Microphone {
    stream: Option<Stream>,
}

impl Microphone {
    pub fn new() -> Self {
        Self { stream: None }
    }

    pub fn start(&mut self, samples: Sender<Vec<f32>>) -> Result<(), String> {
        self.stop();
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "میکروفون پیش‌فرض پیدا نشد.".to_string())?;
        let supported = device
            .default_input_config()
            .map_err(|error| format!("تنظیمات میکروفون در دسترس نیست: {error}"))?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let channels = usize::from(config.channels.max(1));
        let sample_rate = config.sample_rate;

        let stream = match format {
            SampleFormat::F32 => {
                build_stream::<f32>(&device, config, channels, sample_rate, samples)
            }
            SampleFormat::I16 => {
                build_stream::<i16>(&device, config, channels, sample_rate, samples)
            }
            SampleFormat::U16 => {
                build_stream::<u16>(&device, config, channels, sample_rate, samples)
            }
            SampleFormat::I32 => {
                build_stream::<i32>(&device, config, channels, sample_rate, samples)
            }
            SampleFormat::F64 => {
                build_stream::<f64>(&device, config, channels, sample_rate, samples)
            }
            SampleFormat::I8 => build_stream::<i8>(&device, config, channels, sample_rate, samples),
            SampleFormat::U8 => build_stream::<u8>(&device, config, channels, sample_rate, samples),
            other => Err(format!("قالب صدای میکروفون پشتیبانی نمی‌شود: {other}")),
        }
        .map_err(|error| format!("باز کردن میکروفون ناموفق بود: {error}"))?;

        stream
            .play()
            .map_err(|error| format!("شروع ضبط میکروفون ناموفق بود: {error}"))?;
        self.stream = Some(stream);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
            drop(stream);
        }
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    sample_rate: u32,
    samples: Sender<Vec<f32>>,
) -> Result<Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let mut converter = StreamConverter::new(channels, sample_rate);
    let error_callback = |error: cpal::Error| {
        eprintln!("AVA microphone stream error: {error}");
    };
    let stream = device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _info: &cpal::InputCallbackInfo| {
                let out = converter.convert(data);
                if !out.is_empty() {
                    let _ = samples.send(out);
                }
            },
            error_callback,
            None,
        )
        .map_err(|error| error.to_string())?;
    Ok(stream)
}

/// Averages interleaved channels and linearly resamples to 16 kHz.
struct StreamConverter {
    channels: usize,
    /// Source samples per output sample.
    step: f64,
    previous: f32,
    have_previous: bool,
    /// Index of the next source frame.
    frame_index: u64,
    /// Global fractional position of the next output sample.
    next_position: f64,
}

impl StreamConverter {
    fn new(channels: usize, sample_rate: u32) -> Self {
        Self {
            channels: channels.max(1),
            step: (sample_rate.max(1) as f64) / f64::from(SAMPLE_RATE),
            previous: 0.0,
            have_previous: false,
            frame_index: 0,
            next_position: 0.0,
        }
    }

    fn convert<T>(&mut self, interleaved: &[T]) -> Vec<f32>
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let frame_count = interleaved.len() / self.channels;
        let mut out = Vec::with_capacity(((frame_count as f64) / self.step).ceil() as usize + 2);
        for frame in interleaved.chunks_exact(self.channels) {
            let mut mono = 0.0f32;
            for sample in frame {
                mono += sample.to_sample::<f32>();
            }
            mono /= self.channels as f32;
            let index = self.frame_index as f64;
            if !self.have_previous {
                // The very first input frame anchors output position 0.
                out.push(mono);
                self.previous = mono;
                self.have_previous = true;
                self.next_position = self.step;
            } else {
                while self.next_position <= index {
                    let fraction = (self.next_position - (index - 1.0)).clamp(0.0, 1.0) as f32;
                    out.push(self.previous + (mono - self.previous) * fraction);
                    self.next_position += self.step;
                }
                self.previous = mono;
            }
            self.frame_index += 1;
        }
        out
    }
}

impl Default for Microphone {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Audio level in 0..=1, mapped roughly logarithmically for a pleasant meter.
pub fn microphone_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    let rms = (sum / samples.len() as f32).sqrt();
    // -60 dB .. 0 dB -> 0 .. 1
    let db = 20.0 * rms.max(1e-6).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Minimal WAV reader for `--self-test`. Supports 8/16/32-bit PCM and 32-bit
/// float, mono or stereo, and linearly resamples to 16 kHz.
pub fn read_wav_16k(path: &Path) -> Result<Vec<f32>, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let mut offset = 12usize;
    let mut format = None::<(u16, u16, u32, u16)>;
    let mut data = None::<&[u8]>;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let body_start = offset + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        if id == b"fmt " && size >= 16 && body_start + 16 <= bytes.len() {
            let body = &bytes[body_start..body_start + 16];
            let tag = u16::from_le_bytes(body[0..2].try_into().unwrap());
            let channels = u16::from_le_bytes(body[2..4].try_into().unwrap());
            let rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            let bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            data = Some(&bytes[body_start..body_end]);
        }
        offset = body_end + (size & 1);
    }
    let (tag, channels, rate, bits) =
        format.ok_or_else(|| "WAV file has no fmt chunk".to_string())?;
    let data = data.ok_or_else(|| "WAV file has no data chunk".to_string())?;
    let channels = channels.max(1) as usize;
    let mut mono = Vec::new();
    let bytes_per_sample = (bits / 8) as usize;
    if bytes_per_sample == 0 {
        return Err("unsupported WAV bit depth".into());
    }
    for frame in data.chunks_exact(bytes_per_sample * channels) {
        let mut sum = 0.0f32;
        for channel in 0..channels {
            let sample = &frame[channel * bytes_per_sample..(channel + 1) * bytes_per_sample];
            let value = match (tag, bits) {
                (3, 32) => f32::from_le_bytes(sample.try_into().unwrap()),
                (1, 8) => (sample[0] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes(sample.try_into().unwrap()) as f32 / 32768.0,
                (1, 32) => i32::from_le_bytes(sample.try_into().unwrap()) as f32 / 2_147_483_648.0,
                _ => return Err(format!("unsupported WAV encoding tag={tag} bits={bits}")),
            };
            sum += value;
        }
        mono.push(sum / channels as f32);
    }
    if rate == SAMPLE_RATE {
        return Ok(mono);
    }
    if rate == 0 || mono.is_empty() {
        return Err("invalid WAV sample rate".into());
    }
    let out_len = ((mono.len() as u64 * SAMPLE_RATE as u64) / rate as u64).max(1) as usize;
    let mut out = Vec::with_capacity(out_len);
    let ratio = rate as f64 / SAMPLE_RATE as f64;
    for index in 0..out_len {
        let position = index as f64 * ratio;
        let base = position.floor() as usize;
        let fraction = (position - base as f64) as f32;
        let left = mono[base.min(mono.len() - 1)];
        let right = mono[(base + 1).min(mono.len() - 1)];
        out.push(left + (right - left) * fraction);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_has_zero_level_and_speech_is_positive() {
        assert_eq!(microphone_level(&[0.0; 160]), 0.0);
        let tone: Vec<f32> = (0..1600).map(|i| (i as f32 * 0.1).sin() * 0.2).collect();
        assert!(microphone_level(&tone) > 0.2);
    }
}
