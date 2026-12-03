//! Reads a mono WAV file, runs filtered-autocorrelation pitch analysis, prints CSV (empty f0 = unvoiced).
use formant::pitch::{sound_to_pitch_filtered_ac, FilteredAcParams};
fn main() {
    let path = std::env::args().nth(1).expect("usage: pitch_dump <file.wav>");
    let sound = formant::sound::read_wav(&path).expect("cannot read wav (mono PCM/float only)");
    let pitch = sound_to_pitch_filtered_ac(&sound, &FilteredAcParams::default());
    println!("frame,time,f0");
    for i in 0..pitch.frames.len() {
        let f = pitch.value(i).map(|f| format!("{f:.17e}")).unwrap_or_default();
        println!("{},{:.17e},{}", i + 1, pitch.frame_time(i), f);
    }
}
