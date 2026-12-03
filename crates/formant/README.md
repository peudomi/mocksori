# formant

A Rust port of Praat's `Sound: To Formant (burg)...`, kept numerically faithful to Praat
so that it can serve as the base for a real-time formant tool.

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
| male_44k | downsample | 2.3e-7 Hz | 1.6e-7 Hz |
| female_44k (+noise) | downsample | 9.8e-10 Hz | 6.7e-10 Hz |
| glide_16k | downsample | 1.2e-8 Hz | 2.7e-8 Hz |
| low_5500 | upsample x2 | 6.8e-10 Hz | 2.7e-10 Hz |
| same_11k | none | 1.4e-9 Hz | 1.5e-9 Hz |
| noise_22k | downsample | 0.84 Hz | 3.0 Hz |

Frame count, frame times and the number of formants per frame match exactly in all files.
The noise file's deviation sits in the final frames, which contain only resampling-filter ringing;
there a 1-ulp input perturbation alone moves F by ~0.5 Hz (`cargo run --release --example sensitivity`),
so this is the conditioning floor, not a porting difference. The resampled signal itself matches
Praat to 3e-16.

Note: Parselmouth 0.4.x bundles Praat 6.1.38 (2021), whose downsampling differs from current Praat
by up to ~18 Hz on these voiced test files; compare against a current Praat build, not Parselmouth.

## Usage

    cargo test --release
    cargo run --release --bin formant_dump -- file.wav [dt nformants ceiling window preemph] > out.csv
