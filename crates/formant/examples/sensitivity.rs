//! Perturbs the input by ~1 ulp and reports how far each frame's formants move.
use formant::{sound_to_formant_burg, BurgParams, Sound};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut r = hound::WavReader::open(path).unwrap();
    let fs = r.spec().sample_rate as f64;
    let x: Vec<f64> = r.samples::<i32>().map(|s| s.unwrap() as f64 / 32768.0).collect();
    let p = BurgParams::default();
    let base = sound_to_formant_burg(&Sound::from_samples(x.clone(), fs), &p);
    let mut seed = 12345u64;
    let y: Vec<f64> = x.iter().map(|v| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r = ((seed >> 11) as f64 / (1u64 << 53) as f64) - 0.5;
        v * (1.0 + r * 4e-16)
    }).collect();
    let pert = sound_to_formant_burg(&Sound::from_samples(y, fs), &p);
    let mut worst = (0.0, 0);
    for (i, (a, b)) in base.frames.iter().zip(&pert.frames).enumerate() {
        if a.formants.len() != b.formants.len() { println!("frame {} count changed", i + 1); continue; }
        for (fa, fb) in a.formants.iter().zip(&b.formants) {
            let d = (fa.frequency - fb.frequency).abs();
            if d > worst.0 { worst = (d, i + 1); }
        }
    }
    println!("max |dF| under 1-ulp input noise: {:.3e} Hz at frame {}", worst.0, worst.1);
}
