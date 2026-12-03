//! Times one tail analysis (formant + pitch) at 48 kHz.
use formant::realtime::*;
fn main() {
    let fs = 48000.0;
    let x: Vec<f64> = (0..(fs as usize)).map(|i| (i as f64 * 0.03).sin() * 0.3 + (i as f64 * 0.11).sin() * 0.1).collect();
    let (fc, pc) = (TailConfig::default(), PitchTailConfig::default());
    let t = std::time::Instant::now();
    for _ in 0..50 { analyze_tail(&x, fs, &fc); }
    let a = t.elapsed() / 50;
    let t = std::time::Instant::now();
    for _ in 0..50 { analyze_tail_pitch(&x, fs, &pc); }
    println!("formant {:?}, pitch {:?} per hop", a, t.elapsed() / 50);
}
