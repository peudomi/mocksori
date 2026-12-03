//! Compares the filtered-autocorrelation pitch port against Praat 7.0.03 (git 50ea3ed).
//! References: tools/dump_pitch.praat (To Pitch (filtered autocorrelation): 0, 50, 800, 15, no,
//! 0.03, 0.09, 0.50, 0.055, 0.35, 0.14).

use formant::pitch::{sound_to_pitch_filtered_ac, FilteredAcParams};
use formant::sound::read_wav;

#[test]
fn pitch_matches_praat() {
    for name in ["male_44k", "female_44k", "glide_16k", "low_5500", "same_11k", "noise_22k", "hard_44k"] {
        let sound = read_wav(format!("tests/data/{name}.wav")).unwrap();
        let ours = sound_to_pitch_filtered_ac(&sound, &FilteredAcParams::default());
        let text = std::fs::read_to_string(format!("tests/data/{name}.praat-pitch.csv")).unwrap();
        let rows: Vec<Vec<&str>> = text.lines().skip(1).map(|l| l.split(',').collect()).collect();
        assert_eq!(ours.frames.len(), rows.len(), "{name}: frame count");
        for (i, r) in rows.iter().enumerate() {
            let t: f64 = r[1].parse().unwrap();
            assert!((ours.frame_time(i) - t).abs() < 1e-12, "{name}: time of frame {}", i + 1);
            match (ours.value(i), r[2]) {
                (None, "") => {}
                (Some(f), s) if !s.is_empty() => {
                    let p: f64 = s.parse().unwrap();
                    assert!((f - p).abs() < 1e-5, "{name}: frame {} F0 {f} vs {p}", i + 1);
                }
                (o, s) => panic!("{name}: frame {} voicing differs: ours {o:?}, praat {s:?}", i + 1),
            }
        }
    }
}
