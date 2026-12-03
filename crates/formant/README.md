# formant

Rust ports of Praat's `Sound: To Formant (burg)...` and `Sound: To Pitch (filtered autocorrelation)...`,
kept numerically faithful to Praat so that they can serve as the base for a real-time voice tool.

GPL-3.0-or-later (derived from Praat, (c) Paul Boersma & David Weenink).

## What was ported

| Praat source | Rust |
|---|---|
| `fon/Sound_to_Formant.cpp` (`Sound_to_Formant_any_inplace`, `burg`, `Formant_sort`) | `src/lib.rs` |
| `fon/Sound.cpp` (`Sound_resample`, `Sound_upsample`, `Sound_preEmphasize_inplace`) | `src/sound.rs` |
| `melder/NUMinterpol.cpp` (`NUM_interpolate_sinc`, raised-cosine branch) | `src/sound.rs` |
| `dwsys/NUMFourier.cpp` (`NUMrealft` packed layout) | `src/fft.rs` (on `realfft`) |
| `dwsys/NUM2.cpp` (`VECburg`) | `src/lpc.rs` |
| `dwsys/Roots.cpp` (`Polynomial_to_Roots`, polishing, `Roots_fixIntoUnitCircle`) | `src/roots.rs` |

Deliberate substitutions:
- LAPACK `dhseqr` -> nalgebra Schur eigenvalues. Root order can differ, but every root is
  Newton-polished against the polynomial afterwards, as in Praat.
- x87 `long double` -> double-double (`src/xf.rs`), applied to exactly the variables that are
  `long double` in Praat.

Gotcha worth knowing: Praat's bandwidth formula uses C++ `std::norm`, which is |z|^2, not |z|.

## Verification

Reference: Praat 7.0.03 built from git `50ea3ed` (`praat_barren`), script `tools/dump_formant.praat`.
Test sounds are KlattGrid vowels (`tools/make_fixtures.py`) covering all three resampling paths
(downsample, upsample x2, none) plus a noise burst.

| file | path | max dF | max dB |
|---|---|---|---|
| male_44k | downsample | 3.5e-11 Hz | 3.7e-11 Hz |
| female_44k (+noise) | downsample | 2.3e-11 Hz | 3.0e-11 Hz |
| glide_16k | downsample | 9.6e-12 Hz | 1.2e-11 Hz |
| low_5500 | upsample x2 | 6.2e-10 Hz | 6.9e-10 Hz |
| same_11k | none | 1.0e-11 Hz | 3.6e-11 Hz |
| hard_44k | downsample | 9.4e-11 Hz | 3.7e-10 Hz |
| noise_22k | downsample | 0.84 Hz | 3.0 Hz |

Frame count, frame times and the number of formants per frame match exactly in all files.
The noise file's deviation sits in the final frames, which contain only resampling-filter ringing;
there a 1-ulp input perturbation alone moves F by ~0.5 Hz (`cargo run --release --example sensitivity`),
so this is the conditioning floor, not a porting difference. The resampled signal itself matches
Praat to 3e-16.

Note: Parselmouth 0.4.x bundles Praat 6.1.38 (2021), whose downsampling differs from current Praat
by up to ~18 Hz on these voiced test files; compare against a current Praat build, not Parselmouth.

## Pitch (F0)

`pitch::sound_to_pitch_filtered_ac` ports `Sound: To Pitch (filtered autocorrelation)...` with
"very accurate" off (Gaussian low-pass in the spectral domain, Hanning-window autocorrelation,
Brent-maximised sinc interpolation, Viterbi path finder). Praat's manual recommends this method for
intonation since 2023.

Against Praat 7.0.03 (`tools/dump_pitch.praat`, defaults 0, 50, 800, 15, no, 0.03, 0.09, 0.50,
0.055, 0.35, 0.14): frame times and every voiced/unvoiced decision match on all fixtures, F0 within
1.2e-7 Hz. `hard_44k` adds flutter, breathiness, F0 from 68 to 352 Hz, silence and a noise burst;
91 of its 110 frames are voiced in both.

## Live (tail) analysis

`realtime::analyze_tail` runs the same pipeline on the newest 200 ms of audio and reports the frame
centred 40 ms before the newest sample. Against a whole-file analysis (`examples/tail_vs_full.rs`,
whole-file track linearly interpolated to the tail frame's time) on the voiced fixtures:
median deviation 0.05-1.5 Hz, 95th percentile 0.5-15 Hz (worst: F3 of male_44k).

`realtime::analyze_tail_pitch` does the same for F0 with a 300 ms chunk and 60 ms lag. The path
finder only sees the chunk, so this is where live and whole-file results can differ most
(`examples/pitch_tail_vs_full.rs`): on `hard_44k` voicing agrees in 99.3% of frames and F0 differs by
0.3 cents median, 5 cents max.

## Usage

    cargo test --release
    cargo run --release --bin formant_dump -- file.wav [dt nformants ceiling window preemph] > out.csv
    cargo run --release --bin pitch_dump -- file.wav > out.csv
