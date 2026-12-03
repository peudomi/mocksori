//! Background thread: every hop, analyse the newest audio and append a point to the live track.

use crate::audio::Ring;
use formant::realtime::{analyze_tail, analyze_tail_pitch, PitchTailConfig, TailConfig};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct LivePoint {
    /// Seconds since analysis started (frame centre, i.e. already corrected for lag).
    pub t: f64,
    /// Praat frame intensity (peak^2 of the pre-emphasised window) in dB.
    pub db: f64,
    /// F1..F3 frequency and bandwidth; NaN when missing.
    pub f: [f64; 3],
    pub b: [f64; 3],
    /// F0 in Hz (NaN when unvoiced) and the time of its pitch frame.
    pub f0: f64,
    pub f0_t: f64,
}

pub struct Shared {
    pub config: Mutex<TailConfig>,
    pub pitch_config: Mutex<PitchTailConfig>,
    pub track: Mutex<VecDeque<LivePoint>>,
    pub running: AtomicBool,
    pub last_cost: Mutex<Duration>,
}

pub const HOP: Duration = Duration::from_millis(10);
const KEEP_SECONDS: f64 = 10.0;

pub fn spawn(ring: Arc<Mutex<Ring>>, fs: f64, shared: Arc<Shared>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut buf: Vec<f64> = Vec::new();
        let mut last_total = 0u64;
        while shared.running.load(Ordering::Relaxed) {
            let tick = Instant::now();
            let cfg = *shared.config.lock().unwrap();
            let pcfg = *shared.pitch_config.lock().unwrap();
            let need = (cfg.chunk_seconds.max(pcfg.chunk_seconds) * fs).round() as usize;
            let fresh = {
                let r = ring.lock().unwrap();
                if r.total != last_total && r.samples.len() >= need {
                    last_total = r.total;
                    buf.clear();
                    buf.extend(r.samples.range(r.samples.len() - need..));
                    true
                } else {
                    false
                }
            };
            if fresh {
                let now = start.elapsed().as_secs_f64();
                let pitch = analyze_tail_pitch(&buf, fs, &pcfg);
                if let Some(tf) = analyze_tail(&buf, fs, &cfg) {
                    let mut p = LivePoint {
                        t: now - tf.age,
                        db: 10.0 * tf.frame.intensity.max(1e-30).log10(),
                        f: [f64::NAN; 3],
                        b: [f64::NAN; 3],
                        f0: pitch.as_ref().and_then(|pf| pf.f0).unwrap_or(f64::NAN),
                        f0_t: pitch.as_ref().map(|pf| now - pf.age).unwrap_or(f64::NAN),
                    };
                    for (k, fp) in tf.frame.formants.iter().take(3).enumerate() {
                        p.f[k] = fp.frequency;
                        p.b[k] = fp.bandwidth;
                    }
                    let mut track = shared.track.lock().unwrap();
                    track.push_back(p);
                    while track.front().is_some_and(|q| p.t - q.t > KEEP_SECONDS) {
                        track.pop_front();
                    }
                }
                *shared.last_cost.lock().unwrap() = tick.elapsed();
                ctx.request_repaint();
            }
            if let Some(rest) = HOP.checked_sub(tick.elapsed()) {
                std::thread::sleep(rest);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Ring;

    /// Feeds a fixture into the ring buffer at real-time speed and checks the live track
    /// against the KlattGrid targets of the first vowel (/a/: F1 750, F2 1250).
    #[test]
    fn live_thread_tracks_fixture() {
        let s = formant::sound::read_wav("../formant/tests/data/male_44k.wav").unwrap();
        let fs = 1.0 / s.dx;
        let ring = Arc::new(Mutex::new(Ring { samples: VecDeque::new(), capacity: fs as usize * 2, total: 0 }));
        let shared = Arc::new(Shared {
            config: Mutex::new(TailConfig::default()),
            pitch_config: Mutex::new(PitchTailConfig::default()),
            track: Mutex::new(VecDeque::new()),
            running: AtomicBool::new(true),
            last_cost: Mutex::new(Duration::ZERO),
        });
        spawn(ring.clone(), fs, shared.clone(), eframe::egui::Context::default());
        let block = (0.01 * fs) as usize;
        // First vowel lasts 0.4 s; feed all of it. Output starts once 0.3 s (pitch chunk) is buffered.
        for chunk in s.z[..(0.4 * fs) as usize].chunks(block) {
            ring.lock().unwrap().push_test(chunk);
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(30));
        shared.running.store(false, Ordering::Relaxed);
        let track = shared.track.lock().unwrap();
        let f1: Vec<f64> = track.iter().map(|p| p.f[0]).collect();
        let f2: Vec<f64> = track.iter().map(|p| p.f[1]).collect();
        let f0: Vec<f64> = track.iter().map(|p| p.f0).filter(|f| f.is_finite()).collect();
        assert!(track.len() >= 5, "too few live frames: {}", track.len());
        let med = |mut v: Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
        let (m1, m2, m0) = (med(f1), med(f2), med(f0));
        eprintln!("live frames={} median F1={m1:.1} F2={m2:.1} F0={m0:.1}", track.len());
        assert!((m1 - 750.0).abs() < 30.0 && (m2 - 1250.0).abs() < 40.0);
        // The fixture's /a/ glides from 120 to 100 Hz over 0.4 s.
        assert!((100.0..=120.0).contains(&m0), "F0 median {m0}");
    }
}
