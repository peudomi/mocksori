//! Port of Praat's `Sound: To Formant (burg)...` (fon/Sound_to_Formant.cpp and helpers).
//!
//! The goal of this crate is numerical fidelity with Praat, not speed.
//! Indices in comments refer to Praat's 1-based arrays; the Rust code is 0-based.
//!
//! Licensed under GPL-3.0-or-later, as a derivative of Praat
//! (Copyright Paul Boersma, David Weenink).

pub mod fft;
pub mod lpc;
pub mod pitch;
pub mod realtime;
pub mod roots;
pub mod sound;
pub mod xf;

pub use sound::Sound;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormantPoint {
    pub frequency: f64,
    pub bandwidth: f64,
}

#[derive(Clone, Debug, Default)]
pub struct FormantFrame {
    pub intensity: f64,
    pub formants: Vec<FormantPoint>,
}

#[derive(Clone, Debug)]
pub struct Formant {
    pub xmin: f64,
    pub xmax: f64,
    pub dx: f64,
    pub x1: f64,
    pub max_n_formants: usize,
    pub frames: Vec<FormantFrame>,
}

impl Formant {
    /// Time of frame `i` (0-based).
    pub fn frame_time(&self, i: usize) -> f64 {
        self.x1 + i as f64 * self.dx
    }
}

/// Parameters of `Sound: To Formant (burg)...`, with Praat's standard defaults.
#[derive(Clone, Copy, Debug)]
pub struct BurgParams {
    /// Time step in seconds; 0 means 25% of the window length.
    pub time_step: f64,
    pub max_number_of_formants: f64,
    pub formant_ceiling: f64,
    /// Praat's "Window length" (the effective length; the actual window is twice this).
    pub window_length: f64,
    pub pre_emphasis_from: f64,
}

impl Default for BurgParams {
    fn default() -> Self {
        Self {
            time_step: 0.0,
            max_number_of_formants: 5.0,
            formant_ceiling: 5500.0,
            window_length: 0.025,
            pre_emphasis_from: 50.0,
        }
    }
}

/// `Sound_to_Formant_burg`.
pub fn sound_to_formant_burg(sound: &Sound, p: &BurgParams) -> Formant {
    let number_of_poles = sound::melder_iround(2.0 * p.max_number_of_formants) as usize;
    sound_to_formant_any(
        sound,
        p.time_step,
        number_of_poles,
        p.formant_ceiling,
        p.window_length,
        p.pre_emphasis_from,
        50.0,
    )
}

/// `Sound_to_Formant_any` with `which == 1` (Burg).
fn sound_to_formant_any(
    me: &Sound,
    dt: f64,
    number_of_poles: usize,
    maximum_frequency: f64,
    halfdt_window: f64,
    preemphasis_frequency: f64,
    safety_margin: f64,
) -> Formant {
    let nyquist = 0.5 / me.dx;
    let mut sound = if maximum_frequency <= 0.0 || (maximum_frequency / nyquist - 1.0).abs() < 1.0e-12 {
        me.clone()
    } else {
        sound::resample(me, maximum_frequency * 2.0, 50)
    };
    to_formant_inplace(
        &mut sound,
        dt,
        number_of_poles,
        halfdt_window,
        preemphasis_frequency,
        safety_margin,
    )
}

/// `Sound_to_Formant_any_inplace` (Burg branch).
fn to_formant_inplace(
    me: &mut Sound,
    dt_in: f64,
    number_of_poles: usize,
    halfdt_window: f64,
    preemphasis_frequency: f64,
    safety_margin: f64,
) -> Formant {
    let dt = if dt_in > 0.0 { dt_in } else { halfdt_window / 4.0 };
    let nx = me.z.len() as i64;
    let physical_duration = nx as f64 * me.dx;
    let mut dt_window = 2.0 * halfdt_window;
    let mut number_of_frames = 1 + ((physical_duration - dt_window) / dt).floor() as i64;
    let mut nsamp_window = (dt_window / me.dx).floor() as i64;
    let halfnsamp_window = nsamp_window / 2;

    assert!(nsamp_window >= number_of_poles as i64 + 1, "Window too short.");
    let mut t1 = me.x1 + 0.5 * (physical_duration - me.dx - (number_of_frames - 1) as f64 * dt);
    if number_of_frames < 1 {
        number_of_frames = 1;
        t1 = me.x1 + 0.5 * physical_duration;
        dt_window = physical_duration;
        nsamp_window = nx;
    }
    let _ = dt_window;

    let mut thee = Formant {
        xmin: me.xmin,
        xmax: me.xmax,
        dx: dt,
        x1: t1,
        max_n_formants: (number_of_poles + 1) / 2,
        frames: vec![FormantFrame::default(); number_of_frames as usize],
    };

    sound::pre_emphasize_inplace(me, preemphasis_frequency);

    // Gaussian window (1-based i in Praat).
    let n = nsamp_window as usize;
    let mut window = vec![0.0f64; n];
    let imid = 0.5 * (nsamp_window + 1) as f64;
    let edge = (-12.0f64).exp();
    let np1 = (nsamp_window + 1) as f64;
    for (k, w) in window.iter_mut().enumerate() {
        let i = (k + 1) as f64;
        *w = ((-48.0 * (i - imid) * (i - imid) / np1 / np1).exp() - edge) / (1.0 - edge);
    }

    let nyquist = 0.5 / me.dx;
    let mut frame_buf = vec![0.0f64; n];
    let mut coefficients = vec![0.0f64; number_of_poles];

    for iframe in 0..number_of_frames as usize {
        let t = thee.frame_time(iframe);
        let left_sample = me.x_to_low_index(t); // 1-based
        let right_sample = left_sample + 1;
        let mut start_sample = right_sample - halfnsamp_window;
        let mut end_sample = left_sample + halfnsamp_window;
        start_sample = start_sample.max(1);
        end_sample = end_sample.min(nx);

        let mut maximum_intensity = 0.0f64;
        for i in start_sample..=end_sample {
            let v = me.z[(i - 1) as usize];
            if v * v > maximum_intensity {
                maximum_intensity = v * v;
            }
        }
        thee.frames[iframe].intensity = maximum_intensity;
        if maximum_intensity == 0.0 {
            continue; // Burg cannot stand all zeroes
        }

        let actual_len = (end_sample - start_sample + 1) as usize;
        let offset = (start_sample - 1) as usize;
        for k in 0..actual_len {
            frame_buf[k] = me.z[offset + k] * window[k];
        }

        burg(
            &frame_buf[..actual_len],
            &mut coefficients,
            &mut thee.frames[iframe],
            nyquist,
            safety_margin,
        );
    }

    formant_sort(&mut thee);
    thee
}

/// The static `burg` function in Sound_to_Formant.cpp.
fn burg(samples: &[f64], coefficients: &mut [f64], frame: &mut FormantFrame, nyquist: f64, safety_margin: f64) {
    let _a0 = lpc::vec_burg(coefficients, samples);

    // Convert LP coefficients to polynomial (ascending powers):
    // c[1..m] = -a[m..1], c[m+1] = 1.
    let m = coefficients.len();
    let mut poly = vec![0.0f64; m + 1];
    for i in 1..=m {
        poly[i - 1] = -coefficients[m - i];
    }
    poly[m] = 1.0;

    let mut r = roots::polynomial_to_roots(&poly);
    roots::fix_into_unit_circle(&mut r);

    frame.formants.clear();
    for z in &r {
        if z.im >= 0.0 {
            let f = z.im.atan2(z.re).abs() * nyquist / std::f64::consts::PI;
            if f >= safety_margin && f <= nyquist - safety_margin {
                // Praat uses std::norm, which is the SQUARED magnitude |z|^2.
                let b = -(z.norm_sqr().ln()) * nyquist / std::f64::consts::PI;
                frame.formants.push(FormantPoint { frequency: f, bandwidth: b });
            }
        }
    }
}

/// `Formant_sort`: selection sort by frequency, swapping as Praat does.
fn formant_sort(me: &mut Formant) {
    for frame in &mut me.frames {
        let f = &mut frame.formants;
        let n = f.len();
        for i in 0..n.saturating_sub(1) {
            let mut min = f[i].frequency;
            let mut imin = i;
            for j in (i + 1)..n {
                if f[j].frequency < min {
                    min = f[j].frequency;
                    imin = j;
                }
            }
            if imin != i {
                f.swap(i, imin);
            }
        }
    }
}
