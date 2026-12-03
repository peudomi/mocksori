//! Prints the 11 kHz resampled signal, for checking against Praat's `Resample: 11000, 50`.
use formant::{sound, Sound};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut r = hound::WavReader::open(path).unwrap();
    let fs = r.spec().sample_rate as f64;
    let x: Vec<f64> = r.samples::<i32>().map(|s| s.unwrap() as f64 / 32768.0).collect();
    let s = sound::resample(&Sound::from_samples(x, fs), 11000.0, 50);
    println!("v");
    for v in s.z { println!("{v:.20e}"); }
}
