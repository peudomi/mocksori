# Generate synthetic test sounds with Praat's own KlattGrid (via Parselmouth).
import sys, numpy as np, parselmouth
from parselmouth.praat import call
out = sys.argv[1]

def vowel_seq(f0_start, f0_end, vowels, dur_each, fs):
    parts = []
    for (f1, f2, f3) in vowels:
        kg = call("Create KlattGrid from vowel", "v", dur_each, f0_start, f1, 50, f2, 70, f3, 110, 3500, 0.05, 1000)
        # glide the pitch to make the source less trivial
        call(kg, "Remove pitch points between", 0, dur_each)
        call(kg, "Add pitch point", 0, f0_start)
        call(kg, "Add pitch point", dur_each, f0_end)
        parts.append(call(kg, "To Sound"))
    s = call(parts, "Concatenate")
    return call(s, "Resample", fs, 50)

a, i, u, e, o = (750, 1250, 2500), (300, 2300, 3000), (320, 800, 2300), (500, 1900, 2600), (500, 900, 2400)
rng = np.random.default_rng(1)

def save(snd, name, noise=0.0):
    v = snd.values.copy()
    v = v / np.max(np.abs(v)) * 0.7
    if noise:
        v = v + noise * rng.standard_normal(v.shape)
    s = parselmouth.Sound(v, sampling_frequency=snd.sampling_frequency)
    s.save(f"{out}/{name}.wav", "WAV")

save(vowel_seq(120, 100, [a, i, u, e, o], 0.4, 44100), "male_44k")
save(vowel_seq(220, 260, [a, i, u, e, o], 0.4, 44100), "female_44k", noise=0.003)
save(vowel_seq(180, 300, [a, e, i], 0.5, 16000), "glide_16k")
save(vowel_seq(150, 150, [o, a], 0.3, 5500), "low_5500")          # upsample path
save(vowel_seq(200, 200, [i, a], 0.3, 11000), "same_11k")          # no-resample path
# silence + noise burst
v = np.concatenate([np.zeros(8000), 0.2 * rng.standard_normal(8000), np.zeros(4000)])
parselmouth.Sound(v, sampling_frequency=22050).save(f"{out}/noise_22k.wav", "WAV")

# Hard case for pitch: flutter, breathiness, very low and very high F0, silence, fricative noise.
def kg_vowel(dur, f0a, f0b, fmt, flutter=0.0, breath=0.0, asp=0.0):
    f1, f2, f3 = fmt
    kg = call("Create KlattGrid from vowel", "v", dur, f0a, f1, 50, f2, 70, f3, 110, 3500, 0.05, 1000)
    call(kg, "Remove pitch points between", 0, dur)
    call(kg, "Add pitch point", 0, f0a)
    call(kg, "Add pitch point", dur, f0b)
    if flutter:
        call(kg, "Add flutter point", 0, flutter)
    if breath:
        call(kg, "Add breathiness amplitude point", 0, breath)
    if asp:
        call(kg, "Add aspiration amplitude point", 0, asp)
    return call(call(kg, "To Sound"), "Resample", 44100, 50)

parts = [
    kg_vowel(0.5, 75, 68, a, flutter=0.5),             # creaky-ish low male
    parselmouth.Sound(np.zeros(4410), 44100),           # 100 ms silence
    parselmouth.Sound(0.05 * rng.standard_normal(6615), 44100),  # 150 ms fricative-like noise
    kg_vowel(0.5, 180, 350, i, breath=40, asp=30),     # breathy rising
    kg_vowel(0.4, 350, 300, e, flutter=0.3),           # high
    parselmouth.Sound(np.zeros(2205), 44100),
]
hard = call(parts, "Concatenate")
save(hard, "hard_44k", noise=0.002)
