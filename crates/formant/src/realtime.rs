//! Sliding-window ("tail") analysis for live input.
//!
//! Rather than writing a second, streaming implementation of the pipeline, we run the verified
//! batch pipeline (`sound_to_formant_burg`) on the most recent `chunk_seconds` of audio and take
//! the frame closest to `lag_seconds` before the end of the chunk. Staying away from the chunk
//! edge avoids the zero padding and filter edge effects of Praat's FFT-based resampling, so the
//! result tracks a whole-file Praat analysis closely (see `examples/tail_vs_full.rs`).

use crate::{sound_to_formant_burg, BurgParams, FormantFrame, Sound};

#[derive(Clone, Copy, Debug)]
pub struct TailConfig {
    pub params: BurgParams,
    /// Length of audio analysed per update.
    pub chunk_seconds: f64,
    /// How far before the newest sample the reported frame is centred.
    pub lag_seconds: f64,
}

impl Default for TailConfig {
    fn default() -> Self {
        Self {
            params: BurgParams::default(),
            chunk_seconds: 0.2,
            lag_seconds: 0.04,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TailFrame {
    /// Seconds between the frame centre and the newest sample in the chunk.
    pub age: f64,
    pub frame: FormantFrame,
}

/// Analyses the end of `tail` (mono samples at `sampling_frequency`).
/// Returns `None` if `tail` is shorter than the configured chunk.
pub fn analyze_tail(tail: &[f64], sampling_frequency: f64, cfg: &TailConfig) -> Option<TailFrame> {
    let n = (cfg.chunk_seconds * sampling_frequency).round() as usize;
    if tail.len() < n || n == 0 {
        return None;
    }
    let chunk = &tail[tail.len() - n..];
    let sound = Sound::from_samples(chunk.to_vec(), sampling_frequency);
    let formant = sound_to_formant_burg(&sound, &cfg.params);
    let target = sound.xmax - cfg.lag_seconds;
    let (best, t) = (0..formant.frames.len())
        .map(|i| (i, formant.frame_time(i)))
        .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()))?;
    Some(TailFrame {
        age: sound.xmax - t,
        frame: formant.frames[best].clone(),
    })
}

/// Tail analysis for F0, same idea as [`analyze_tail`]. The path finder (Viterbi) only sees the
/// chunk, so frames near the end lack future context; `lag_seconds` trades latency for stability.
#[derive(Clone, Copy, Debug)]
pub struct PitchTailConfig {
    pub params: crate::pitch::FilteredAcParams,
    pub chunk_seconds: f64,
    pub lag_seconds: f64,
}

impl Default for PitchTailConfig {
    fn default() -> Self {
        Self {
            params: crate::pitch::FilteredAcParams::default(),
            chunk_seconds: 0.3,
            lag_seconds: 0.06,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PitchTailFrame {
    pub age: f64,
    /// F0 in Hz, `None` if unvoiced.
    pub f0: Option<f64>,
}

pub fn analyze_tail_pitch(tail: &[f64], sampling_frequency: f64, cfg: &PitchTailConfig) -> Option<PitchTailFrame> {
    let n = (cfg.chunk_seconds * sampling_frequency).round() as usize;
    if tail.len() < n || n == 0 {
        return None;
    }
    let sound = Sound::from_samples(tail[tail.len() - n..].to_vec(), sampling_frequency);
    let pitch = crate::pitch::sound_to_pitch_filtered_ac(&sound, &cfg.params);
    let target = sound.xmax - cfg.lag_seconds;
    let (best, t) = (0..pitch.frames.len())
        .map(|i| (i, pitch.frame_time(i)))
        .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()))?;
    Some(PitchTailFrame { age: sound.xmax - t, f0: pitch.value(best) })
}
