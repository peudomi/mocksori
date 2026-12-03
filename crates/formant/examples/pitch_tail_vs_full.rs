//! Measures tail (live) F0 against whole-file F0: voicing agreement and F0 deviation
//! (whole-file track linearly interpolated, only where both neighbouring frames are voiced).
use formant::pitch::{sound_to_pitch_filtered_ac, FilteredAcParams};
use formant::realtime::{analyze_tail_pitch, PitchTailConfig};
use formant::sound::read_wav;

fn main() {
    let s = read_wav(std::env::args().nth(1).unwrap()).unwrap();
    let fs = 1.0 / s.dx;
    let full = sound_to_pitch_filtered_ac(&s, &FilteredAcParams::default());
    for chunk in [0.2, 0.3, 0.5] {
        for lag in [0.04, 0.06, 0.08, 0.12] {
            let cfg = PitchTailConfig { chunk_seconds: chunk, lag_seconds: lag, ..Default::default() };
            let (mut agree, mut total, mut devs) = (0, 0, Vec::new());
            let mut end = (chunk * fs) as usize;
            while end <= s.z.len() {
                if let Some(tf) = analyze_tail_pitch(&s.z[..end], fs, &cfg) {
                    let t = end as f64 / fs - tf.age;
                    let x = (t - full.x1) / full.dx;
                    let i = x.round() as usize;
                    if i < full.frames.len() {
                        total += 1;
                        if tf.f0.is_some() == full.value(i).is_some() { agree += 1; }
                        let k = x.floor() as usize;
                        if let (Some(f), Some(a), Some(b)) = (tf.f0, full.value(k), full.value(k + 1)) {
                            let w = x - k as f64;
                            devs.push((1200.0 * (f / (a * (1.0 - w) + b * w)).log2()).abs()); // cents
                        }
                    }
                }
                end += (0.01 * fs) as usize;
            }
            devs.sort_by(f64::total_cmp);
            let q = |p: f64| devs[((devs.len() - 1) as f64 * p) as usize];
            println!("chunk {:.1}s lag {:>3.0}ms: voicing agree {:5.1}%  |dF0| median {:.2} p95 {:.2} max {:.2} cents (n={})",
                chunk, lag * 1e3, 100.0 * agree as f64 / total as f64, q(0.5), q(0.95), q(1.0), devs.len());
        }
    }
}
