//! Compares the port against reference output of Praat 7.0.03 (built from git 50ea3ed).
//! References were produced with tools/dump_formant.praat (To Formant (burg): 0, 5, 5500, 0.025, 50).

use formant::{sound::read_wav, sound_to_formant_burg, BurgParams};

struct Row {
    time: f64,
    n: usize,
    f: Vec<(f64, f64)>,
}

fn load(name: &str) -> Vec<Row> {
    let text = std::fs::read_to_string(format!("tests/data/{name}.praat.csv")).unwrap();
    text.lines()
        .skip(1)
        .map(|l| {
            let c: Vec<&str> = l.split(',').collect();
            let n: usize = c[3].parse().unwrap();
            let f = (0..n)
                .map(|k| (c[4 + 2 * k].parse().unwrap(), c[5 + 2 * k].parse().unwrap()))
                .collect();
            Row { time: c[1].parse().unwrap(), n, f }
        })
        .collect()
}

/// Returns the largest frequency and bandwidth deviation in Hz.
fn check(name: &str) -> (f64, f64) {
    let sound = read_wav(format!("tests/data/{name}.wav")).unwrap();
    let ours = sound_to_formant_burg(&sound, &BurgParams::default());
    let reference = load(name);
    assert_eq!(ours.frames.len(), reference.len(), "{name}: frame count");
    let (mut df, mut db) = (0.0f64, 0.0f64);
    for (i, (fr, r)) in ours.frames.iter().zip(&reference).enumerate() {
        assert!((ours.frame_time(i) - r.time).abs() < 1e-12, "{name}: time of frame {}", i + 1);
        assert_eq!(fr.formants.len(), r.n, "{name}: formant count of frame {}", i + 1);
        for (a, &(f, b)) in fr.formants.iter().zip(&r.f) {
            df = df.max((a.frequency - f).abs());
            db = db.max((a.bandwidth - b).abs());
        }
    }
    (df, db)
}

#[test]
fn voiced_files_match_praat() {
    // Praat's reference values are printed with ~15 significant digits; 1e-5 Hz is far below
    // anything audible and well above the observed ~1e-7 Hz agreement.
    for name in ["male_44k", "female_44k", "glide_16k", "low_5500", "same_11k", "hard_44k"] {
        let (df, db) = check(name);
        assert!(df < 1e-5 && db < 1e-5, "{name}: dF={df:e} dB={db:e}");
    }
}

#[test]
fn noise_file_matches_within_conditioning() {
    // The last frames of this file contain only the resampling filter's ringing; there the LPC
    // is so ill-conditioned that a 1-ulp input perturbation moves F by ~0.5 Hz
    // (see examples/sensitivity.rs). We require structural equality and a loose bound.
    let (df, db) = check("noise_22k");
    assert!(df < 2.0 && db < 10.0, "dF={df:e} dB={db:e}");
}
