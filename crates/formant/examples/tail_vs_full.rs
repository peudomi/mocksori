//! Measures how far tail (live) analysis deviates from a whole-file analysis.
//! For each lag, slides the chunk end over the file in 10 ms steps and compares F1..F3 of the
//! tail frame with the whole-file track linearly interpolated at the same time.
//! Only frames with peak^2 above -40 dB re the file maximum and matching formant counts are used.
//! Usage: tail_vs_full <file.wav>
use formant::{realtime::{analyze_tail, TailConfig}, sound::read_wav, sound_to_formant_burg, BurgParams};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let s = read_wav(&path).unwrap();
    let fs = 1.0 / s.dx;
    let full = sound_to_formant_burg(&s, &BurgParams::default());
    let imax = full.frames.iter().map(|f| f.intensity).fold(0.0, f64::max);
    let interp = |t: f64, k: usize| -> Option<f64> {
        let x = (t - full.x1) / full.dx;
        let i = x.floor() as isize;
        if i < 0 || i as usize + 1 >= full.frames.len() { return None; }
        let (a, b) = (&full.frames[i as usize], &full.frames[i as usize + 1]);
        let fa = a.formants.get(k)?.frequency;
        let fb = b.formants.get(k)?.frequency;
        // skip formant-count changes and jumps, where interpolation is meaningless
        if a.formants.len() != b.formants.len() || (fa - fb).abs() > 50.0 { return None; }
        let w = x - i as f64;
        Some(fa * (1.0 - w) + fb * w)
    };
    for lag in [0.03, 0.04, 0.05, 0.06, 0.08] {
        let cfg = TailConfig { lag_seconds: lag, ..Default::default() };
        let mut devs = vec![Vec::new(); 3];
        let step = (0.01 * fs) as usize;
        let mut end = (cfg.chunk_seconds * fs) as usize;
        while end <= s.z.len() {
            if let Some(tf) = analyze_tail(&s.z[..end], fs, &cfg) {
                let t = end as f64 / fs - tf.age;
                if tf.frame.intensity > imax * 1e-4 {
                    for k in 0..3 {
                        if let (Some(f), Some(r)) = (tf.frame.formants.get(k), interp(t, k)) {
                            devs[k].push((f.frequency - r).abs());
                        }
                    }
                }
            }
            end += step;
        }
        let q = |v: &mut Vec<f64>, p: f64| { v.sort_by(f64::total_cmp); v[((v.len() - 1) as f64 * p) as usize] };
        print!("lag {:>3.0} ms:", lag * 1000.0);
        for (k, v) in devs.iter_mut().enumerate() {
            print!("  F{} median {:6.2} p95 {:7.2} Hz (n={})", k + 1, q(v, 0.5), q(v, 0.95), v.len());
        }
        println!();
    }
}
