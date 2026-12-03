# mocksori

Live vowel chart (F1 x F2) and F0 track for voice practice, with reference recordings overlaid,
built on faithful Rust ports of Praat's formant and pitch analysis.

![screenshot](docs/screenshot.png)

| crate | what |
|---|---|
| [`crates/formant`](crates/formant) | Ports of Praat's `To Formant (burg)` and `To Pitch (filtered autocorrelation)`, verified against Praat 7.0.03 |
| [`crates/mocksori`](crates/mocksori) | egui app: microphone input, live F1-F2 chart, F0 track, reference overlay, median comparison |

## Running

    cargo run --release -p mocksori                                   # microphone
    cargo run --release -p mocksori -- ref1.wav ref2.wav              # preload references
    cargo run --release -p mocksori -- --simulate input.wav ref.wav   # file instead of mic (loops)

Linux needs ALSA headers to build (`libasound2-dev` on Debian/Ubuntu).

## How it works

- Every 10 ms the newest 200 ms of input goes through the same pipeline as Praat's
  `To Formant (burg): 0, 5, <ceiling>, 0.025, 50`; the frame 40 ms before the newest sample is shown.
  That tracks a whole-file analysis within ~1 Hz median (details in `crates/formant/README.md`).
- F0 uses Praat's filtered autocorrelation (floor 50 Hz, top 800 Hz) on the newest 300 ms,
  shown 60 ms behind. The comparison table gives the live-vs-reference F0 difference in cents.
- References (WAV, any channel count) are analysed once as whole files and re-analysed when the
  formant ceiling changes. Use the same ceiling for live input and references.
- Gate: live frames below an absolute level, reference frames more than N dB below the file's
  loudest frame, and frames with B1 or B2 above a limit are hidden and excluded from medians.
- The comparison table pools all vowels in the window, so it is only meaningful when live input
  and reference contain the same vowel or text.

License: GPL-3.0-or-later (the formant crate is derived from Praat).
