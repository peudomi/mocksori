//! Prints whole-file vs tail frames side by side at a given chunk end.
use formant::{realtime::{analyze_tail, TailConfig}, sound::read_wav, sound_to_formant_burg, BurgParams};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = read_wav(&a[1]).unwrap();
    let end_t: f64 = a[2].parse().unwrap();
    let fs = 1.0 / s.dx;
    let full = sound_to_formant_burg(&s, &BurgParams::default());
    let end = (end_t * fs) as usize;
    let tf = analyze_tail(&s.z[..end], fs, &TailConfig::default()).unwrap();
    let t = end as f64 / fs - tf.age;
    let i = ((t - full.x1) / full.dx).round() as usize;
    let fmt = |f: &formant::FormantFrame| f.formants.iter().map(|p| format!("{:.0}({:.0})", p.frequency, p.bandwidth)).collect::<Vec<_>>().join(" ");
    println!("t={t:.4} full t={:.4}\n full: {}\n tail: {}", full.frame_time(i), fmt(&full.frames[i]), fmt(&tf.frame));
}
