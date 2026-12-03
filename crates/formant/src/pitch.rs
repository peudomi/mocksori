//! Port of Praat's `Sound: To Pitch (filtered autocorrelation)...`
//! (fon/Sound_to_Pitch.cpp: Sound_to_Pitch_filteredAc, Sound_to_Pitch_any, Sound_into_PitchFrame;
//! fon/Pitch.cpp: Pitch_pathFinder; melder/NUMinterpol.cpp: NUMimproveMaximum;
//! dwsys/NUM2.cpp: NUMminimize_brent; fon/Sound_and_Spectrum.cpp: Sound_to_Spectrum, Spectrum_to_Sound).
//!
//! Only the autocorrelation-with-Hanning-window method (`AC_HANNING`) is ported, which is what
//! both "raw ac" and "filtered ac" use when "very accurate" is off.

use crate::fft;
use crate::sound::{interpolate_sinc, round_up_to_power_of_two, Sound};
use crate::xf::Xf;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PitchCandidate {
    pub frequency: f64,
    pub strength: f64,
}

#[derive(Clone, Debug, Default)]
pub struct PitchFrame {
    /// Local peak relative to the global peak (0..1).
    pub intensity: f64,
    /// After path finding, candidate 0 is the chosen one.
    pub candidates: Vec<PitchCandidate>,
}

#[derive(Clone, Debug)]
pub struct Pitch {
    pub xmin: f64,
    pub xmax: f64,
    pub dx: f64,
    pub x1: f64,
    pub ceiling: f64,
    pub frames: Vec<PitchFrame>,
}

impl Pitch {
    pub fn frame_time(&self, i: usize) -> f64 {
        self.x1 + i as f64 * self.dx
    }

    /// F0 of frame `i` in Hz, or `None` if unvoiced (as `Get value in frame`).
    pub fn value(&self, i: usize) -> Option<f64> {
        let f = self.frames[i].candidates.first()?.frequency;
        is_voiced(f, self.ceiling).then_some(f)
    }
}

/// `Pitch_util_frequencyIsVoiced`.
fn is_voiced(f: f64, ceiling: f64) -> bool {
    f > 0.0 && f < ceiling
}

fn log2(x: f64) -> f64 {
    x.ln() * std::f64::consts::LOG2_E
}

/// Parameters of `Sound: To Pitch (filtered autocorrelation)...`, with Praat's defaults.
#[derive(Clone, Copy, Debug)]
pub struct FilteredAcParams {
    pub time_step: f64,
    pub pitch_floor: f64,
    pub pitch_top: f64,
    pub max_candidates: usize,
    pub attenuation_at_top: f64,
    pub silence_threshold: f64,
    pub voicing_threshold: f64,
    pub octave_cost: f64,
    pub octave_jump_cost: f64,
    pub voiced_unvoiced_cost: f64,
}

impl Default for FilteredAcParams {
    fn default() -> Self {
        Self {
            time_step: 0.0,
            pitch_floor: 50.0,
            pitch_top: 800.0,
            max_candidates: 15,
            attenuation_at_top: 0.03,
            silence_threshold: 0.09,
            voicing_threshold: 0.50,
            octave_cost: 0.055,
            octave_jump_cost: 0.35,
            voiced_unvoiced_cost: 0.14,
        }
    }
}

/// `Sound_to_Pitch_filteredAc` with "very accurate" off.
pub fn sound_to_pitch_filtered_ac(me: &Sound, p: &FilteredAcParams) -> Pitch {
    let cutoff = p.pitch_top / (-2.0 * p.attenuation_at_top.ln()).sqrt();
    let filtered = gaussian_lowpass(me, cutoff);
    sound_to_pitch_any(
        &filtered,
        3.0,
        p.time_step,
        p.pitch_floor,
        p.pitch_top,
        p.max_candidates,
        p.silence_threshold,
        p.voicing_threshold,
        p.octave_cost,
        p.octave_jump_cost,
        p.voiced_unvoiced_cost,
    )
}

/// Sound_to_Spectrum (fast) -> multiply by exp(-0.5 (f/fc)^2) -> Spectrum_to_Sound -> first nx samples.
fn gaussian_lowpass(me: &Sound, cutoff: f64) -> Sound {
    let nx = me.z.len();
    let n = round_up_to_power_of_two(nx);
    let mut data = vec![0.0f64; n];
    data[..nx].copy_from_slice(&me.z);
    fft::forward_fftpack(&mut data);

    let nf = n / 2 + 1;
    let sdx = 1.0 / (me.dx * n as f64);
    let scaling = me.dx;
    // Spectrum re/im (1-based bins in Praat; 0-based here).
    let mut re = vec![0.0f64; nf];
    let mut im = vec![0.0f64; nf];
    re[0] = data[0] * scaling;
    for i in 1..nf - 1 {
        re[i] = data[2 * i - 1] * scaling;
        im[i] = data[2 * i] * scaling;
    }
    re[nf - 1] = data[n - 1] * scaling;
    for ibin in 0..nf {
        let f = ibin as f64 * sdx;
        let factor = (-0.5 * (f / cutoff) * (f / cutoff)).exp();
        re[ibin] *= factor;
        im[ibin] *= factor;
    }
    // Spectrum_to_Sound: back into FFTPACK layout scaled by the spectrum's dx, then inverse.
    let mut amp = vec![0.0f64; n];
    amp[0] = re[0] * sdx;
    for i in 1..nf - 1 {
        amp[2 * i - 1] = re[i] * sdx;
        amp[2 * i] = im[i] * sdx;
    }
    amp[n - 1] = re[nf - 1] * sdx;
    fft::backward_fftpack(&mut amp);
    Sound { z: amp[..nx].to_vec(), ..me.clone() }
}

/// `NUMminimize_brent`.
fn minimize_brent(f: impl Fn(f64) -> f64, mut a: f64, mut b: f64, tol: f64) -> (f64, f64) {
    const GOLDEN: f64 = 1.0 - 0.618_033_988_749_894_8;
    let sqrt_epsilon = (f64::EPSILON * 0.5).sqrt();
    let mut v = a + GOLDEN * (b - a);
    let mut fv = f(v);
    let mut x = v;
    let mut w = v;
    let mut fx = fv;
    let mut fw = fv;
    for _ in 0..60 {
        let middle_range = (a + b) / 2.0;
        let tol_act = sqrt_epsilon * x.abs() + tol / 3.0;
        let range = b - a;
        if (x - middle_range).abs() + range / 2.0 <= 2.0 * tol_act {
            return (x, fx);
        }
        let mut new_step = GOLDEN * if x < middle_range { b - x } else { a - x };
        if (x - w).abs() >= tol_act {
            let t = (x - w) * (fx - fv);
            let mut q = (x - v) * (fx - fw);
            let mut p = (x - v) * q - (x - w) * t;
            q = 2.0 * (q - t);
            if q > 0.0 {
                p = -p;
            } else {
                q = -q;
            }
            if p.abs() < (new_step * q).abs() && p > q * (a - x + 2.0 * tol_act) && p < q * (b - x - 2.0 * tol_act) {
                new_step = p / q;
            }
        }
        if new_step.abs() < tol_act {
            new_step = if new_step > 0.0 { tol_act } else { -tol_act };
        }
        let t = x + new_step;
        let ft = f(t);
        if ft <= fx {
            if t < x {
                b = x;
            } else {
                a = x;
            }
            v = w;
            w = x;
            x = t;
            fv = fw;
            fw = fx;
            fx = ft;
        } else {
            if t < x {
                a = t;
            } else {
                b = t;
            }
            if ft <= fw || w == x {
                v = w;
                w = t;
                fv = fw;
                fw = ft;
            } else if ft <= fv || v == x || v == w {
                v = t;
                fv = ft;
            }
        }
    }
    (x, fx)
}

/// `NUMimproveMaximum` with sinc interpolation of depth `value_depth` (70 or 700).
/// `ixmid` is 1-based in `y`. Returns (maximum value, 1-based real position).
fn improve_maximum(y: &[f64], ixmid: i64, value_depth: i64) -> (f64, f64) {
    if ixmid <= 1 {
        return (y[0], 1.0);
    }
    if ixmid >= y.len() as i64 {
        return (y[y.len() - 1], y.len() as f64);
    }
    let (x, fx) = minimize_brent(
        |x| -interpolate_sinc(y, x, value_depth),
        (ixmid - 1) as f64,
        (ixmid + 1) as f64,
        1e-10,
    );
    (-fx, x)
}

/// `Sound_to_Pitch_any` for method AC_HANNING.
#[allow(clippy::too_many_arguments)]
fn sound_to_pitch_any(
    me: &Sound,
    periods_per_window: f64,
    dt: f64,
    pitch_floor: f64,
    mut pitch_ceiling: f64,
    mut maxn_candidates: usize,
    silence_threshold: f64,
    voicing_threshold: f64,
    octave_cost: f64,
    octave_jump_cost: f64,
    voiced_unvoiced_cost: f64,
) -> Pitch {
    const BRENT_DEPTH: i64 = 70; // NUM_PEAK_INTERPOLATE_SINC70
    const INTERPOLATION_DEPTH: f64 = 0.5;
    let nx = me.z.len() as i64;

    if (maxn_candidates as f64) < pitch_ceiling / pitch_floor {
        maxn_candidates = (pitch_ceiling / pitch_floor).floor() as usize;
    }
    let dt = if dt <= 0.0 { periods_per_window / pitch_floor / 4.0 } else { dt };
    let duration = me.dx * nx as f64;
    assert!(pitch_floor >= periods_per_window / duration, "pitch floor too low for this sound");

    let nsamp_period = (1.0 / me.dx / pitch_floor).floor() as i64;
    let halfnsamp_period = nsamp_period / 2 + 1;
    pitch_ceiling = pitch_ceiling.min(0.5 / me.dx);

    let dt_window = periods_per_window / pitch_floor;
    let nsamp_window0 = (dt_window / me.dx).floor() as i64;
    let halfnsamp_window = nsamp_window0 / 2 - 1;
    assert!(halfnsamp_window >= 2, "Analysis window too short.");
    let nsamp_window = halfnsamp_window * 2;

    let maximum_lag = ((nsamp_window as f64 / periods_per_window).floor() as i64 + 2).min(nsamp_window);

    // Sampled_shortTermAnalysis
    assert!(dt_window <= duration, "shorter than window length");
    let number_of_frames = ((duration - dt_window) / dt).floor() as i64 + 1;
    let our_mid_time = me.x1 - 0.5 * me.dx + 0.5 * duration;
    let t1 = our_mid_time - 0.5 * (number_of_frames as f64 * dt) + 0.5 * dt;

    let mut thee = Pitch {
        xmin: me.xmin,
        xmax: me.xmax,
        dx: dt,
        x1: t1,
        ceiling: pitch_ceiling,
        frames: vec![
            PitchFrame { intensity: 0.0, candidates: vec![PitchCandidate::default(); maxn_candidates] };
            number_of_frames as usize
        ],
    };

    // Global peak of the mean-subtracted sound.
    let mut sum = Xf::ZERO;
    for &v in &me.z {
        sum += Xf::new(v);
    }
    let mean = (sum / Xf::new(nx as f64)).to_f64();
    let global_peak = me.z.iter().map(|&v| (v - mean).abs()).fold(0.0, f64::max);
    if global_peak == 0.0 {
        return thee;
    }

    let mut nsamp_fft: i64 = 1;
    while (nsamp_fft as f64) < nsamp_window as f64 * (1.0 + INTERPOLATION_DEPTH) {
        nsamp_fft *= 2;
    }
    let nfft = nsamp_fft as usize;
    let nw = nsamp_window as usize;

    // Hanning window and its normalized autocorrelation.
    let window: Vec<f64> = (1..=nw)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (nsamp_window + 1) as f64).cos())
        .collect();
    let mut window_r = vec![0.0f64; nfft];
    window_r[..nw].copy_from_slice(&window);
    fft::forward_fftpack(&mut window_r);
    // 1-based Praat indices i -> 0-based i-1.
    window_r[0] *= window_r[0];
    let mut i = 2;
    while i < nfft {
        window_r[i - 1] = window_r[i - 1] * window_r[i - 1] + window_r[i] * window_r[i];
        window_r[i] = 0.0;
        i += 2;
    }
    window_r[nfft - 1] *= window_r[nfft - 1];
    fft::backward_fftpack(&mut window_r);
    let w0 = window_r[0];
    for v in window_r.iter_mut().take(nw).skip(1) {
        *v /= w0;
    }
    window_r[0] = 1.0;

    let brent_ixmax = (nsamp_window as f64 * INTERPOLATION_DEPTH).floor() as i64;

    let mut frame = vec![0.0f64; nfft];
    let mut ac = vec![0.0f64; nfft];
    let rlen = (2 * brent_ixmax + 1) as usize; // r[-brent_ixmax ..= brent_ixmax]
    let mut r = vec![0.0f64; rlen];
    let mut imax = vec![0i64; maxn_candidates + 1];

    for iframe in 0..number_of_frames as usize {
        let t = thee.frame_time(iframe);
        let pf = &mut thee.frames[iframe];

        let left_sample = ((t - me.x1) / me.dx + 1.0).floor() as i64;
        let right_sample = left_sample + 1;
        let z = |i: i64| me.z[(i - 1) as usize];

        // Local mean over one longest period to both sides.
        let start = right_sample - nsamp_period;
        let end = left_sample + nsamp_period;
        assert!(start >= 1 && end <= nx);
        let mut local_mean = 0.0f64;
        for i in start..=end {
            local_mean += z(i);
        }
        local_mean /= (2 * nsamp_period) as f64;

        let start = right_sample - halfnsamp_window;
        let end = left_sample + halfnsamp_window;
        assert!(start >= 1 && end <= nx);
        for j in 0..nw {
            frame[j] = (z(start + j as i64) - local_mean) * window[j];
        }
        frame[nw..].fill(0.0);

        // Local peak over half a longest period to both sides (1-based j in the frame).
        let ps = (halfnsamp_window + 1 - halfnsamp_period).max(1);
        let pe = (halfnsamp_window + halfnsamp_period).min(nsamp_window);
        let mut local_peak = 0.0f64;
        for j in ps..=pe {
            let v = frame[(j - 1) as usize].abs();
            if v > local_peak {
                local_peak = v;
            }
        }
        pf.intensity = if local_peak > global_peak { 1.0 } else { local_peak / global_peak };

        // Autocorrelation via the power spectrum.
        ac.fill(0.0);
        fft::forward_fftpack(&mut frame);
        ac[0] += frame[0] * frame[0];
        let mut i = 2;
        while i < nfft {
            ac[i - 1] += frame[i - 1] * frame[i - 1] + frame[i] * frame[i];
            i += 2;
        }
        ac[nfft - 1] += frame[nfft - 1] * frame[nfft - 1];
        fft::backward_fftpack(&mut ac);

        let ri = |lag: i64| (lag + brent_ixmax) as usize;
        r[ri(0)] = 1.0;
        for i in 1..=brent_ixmax {
            let v = ac[i as usize] / (ac[0] * window_r[i as usize]);
            r[ri(i)] = v;
            r[ri(-i)] = v;
        }

        pf.candidates.clear();
        pf.candidates.push(PitchCandidate { frequency: 0.0, strength: 0.0 });
        if local_peak == 0.0 {
            continue;
        }

        imax[1] = 0;
        let rv = |lag: i64| r[ri(lag)];
        let mut i = 2;
        while i < maximum_lag && i < brent_ixmax {
            if rv(i) > 0.5 * voicing_threshold && rv(i) > rv(i - 1) && rv(i) >= rv(i + 1) {
                let mut place = 0usize;
                let dr = 0.5 * (rv(i + 1) - rv(i - 1));
                let d2r = (rv(i) - rv(i - 1)) + (rv(i) - rv(i + 1));
                let frequency_of_maximum = 1.0 / me.dx / (i as f64 + dr / d2r);
                let offset = -brent_ixmax - 1;
                // r slice from lag -brent_ixmax, size brent_ixmax - offset = 2*brent_ixmax + 1.
                let mut strength_of_maximum =
                    interpolate_sinc(&r, 1.0 / me.dx / frequency_of_maximum - offset as f64, 30);
                if strength_of_maximum > 1.0 {
                    strength_of_maximum = 1.0 / strength_of_maximum;
                }
                let n_cand = pf.candidates.len();
                if n_cand < maxn_candidates {
                    pf.candidates.push(PitchCandidate::default());
                    place = n_cand + 1; // 1-based
                } else {
                    let mut weakest = 2.0f64;
                    for iweak in 2..=maxn_candidates {
                        let c = pf.candidates[iweak - 1];
                        let local_strength = c.strength - octave_cost * log2(pitch_floor / c.frequency);
                        if local_strength < weakest {
                            weakest = local_strength;
                            place = iweak;
                        }
                    }
                    if strength_of_maximum - octave_cost * log2(pitch_floor / frequency_of_maximum) <= weakest {
                        place = 0;
                    }
                }
                if place != 0 {
                    pf.candidates[place - 1] = PitchCandidate { frequency: frequency_of_maximum, strength: strength_of_maximum };
                    imax[place] = i;
                }
            }
            i += 1;
        }

        // Second pass: maximize the sinc-interpolated correlation.
        for i in 2..=pf.candidates.len() {
            let c = &mut pf.candidates[i - 1];
            if c.frequency > 0.0 / me.dx {
                let offset = -brent_ixmax - 1;
                let depth = if c.frequency > 0.3 / me.dx { 700 } else { BRENT_DEPTH };
                let (mut ymid, mut xmid) = improve_maximum(&r, imax[i] - offset, depth);
                xmid += offset as f64;
                c.frequency = 1.0 / me.dx / xmid;
                if ymid > 1.0 {
                    ymid = 1.0 / ymid;
                }
                c.strength = ymid;
            }
        }
    }

    path_finder(
        &mut thee,
        silence_threshold,
        voicing_threshold,
        octave_cost,
        octave_jump_cost,
        voiced_unvoiced_cost,
        pitch_ceiling,
    );
    thee
}

/// `Pitch_pathFinder` without formant pulling.
fn path_finder(
    me: &mut Pitch,
    silence_threshold: f64,
    voicing_threshold: f64,
    octave_cost: f64,
    mut octave_jump_cost: f64,
    mut voiced_unvoiced_cost: f64,
    ceiling: f64,
) {
    let nx = me.frames.len();
    let maxn = me.frames.iter().map(|f| f.candidates.len()).max().unwrap_or(0);
    let correction = 0.01 / me.dx;
    octave_jump_cost *= correction;
    voiced_unvoiced_cost *= correction;
    me.ceiling = ceiling;

    let mut delta = vec![vec![0.0f64; maxn]; nx];
    let mut psi = vec![vec![0usize; maxn]; nx];

    for (iframe, frame) in me.frames.iter().enumerate() {
        let mut unvoiced_strength = if silence_threshold <= 0.0 {
            0.0
        } else {
            2.0 - frame.intensity / (silence_threshold / (1.0 + voicing_threshold))
        };
        unvoiced_strength = voicing_threshold + unvoiced_strength.max(0.0);
        for (icand, c) in frame.candidates.iter().enumerate() {
            delta[iframe][icand] = if !is_voiced(c.frequency, ceiling) {
                unvoiced_strength
            } else {
                c.strength - octave_cost * log2(ceiling / c.frequency)
            };
        }
    }

    for iframe in 1..nx {
        let (prev_rows, cur_rows) = delta.split_at_mut(iframe);
        let prev_delta = &prev_rows[iframe - 1];
        let cur_delta = &mut cur_rows[0];
        let prev = &me.frames[iframe - 1];
        let cur = &me.frames[iframe];
        for (icand2, c2) in cur.candidates.iter().enumerate() {
            let f2 = c2.frequency;
            let mut maximum = -1e30f64;
            let mut place = 0usize;
            for (icand1, c1) in prev.candidates.iter().enumerate() {
                let f1 = c1.frequency;
                let prev_voiceless = !is_voiced(f1, ceiling);
                let cur_voiceless = !is_voiced(f2, ceiling);
                let transition_cost = if cur_voiceless {
                    if prev_voiceless { 0.0 } else { voiced_unvoiced_cost }
                } else if prev_voiceless {
                    voiced_unvoiced_cost
                } else {
                    octave_jump_cost * log2(f1 / f2).abs()
                };
                let value = prev_delta[icand1] - transition_cost + cur_delta[icand2];
                if value > maximum {
                    maximum = value;
                    place = icand1;
                }
            }
            cur_delta[icand2] = maximum;
            psi[iframe][icand2] = place;
        }
    }

    let last = nx - 1;
    let mut place = 0usize;
    let mut maximum = delta[last][0];
    for icand in 1..me.frames[last].candidates.len() {
        if delta[last][icand] > maximum {
            place = icand;
            maximum = delta[last][icand];
        }
    }
    for iframe in (0..nx).rev() {
        me.frames[iframe].candidates.swap(0, place);
        place = psi[iframe][place];
    }
}
