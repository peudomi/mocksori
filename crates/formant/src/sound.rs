//! Minimal mono `Sound` plus the resampling and pre-emphasis used by the formant analysis.
//! Ports of fon/Sound.cpp (Sound_resample, Sound_upsample, Sound_preEmphasize_inplace)
//! and melder/NUMinterpol.cpp (NUM_interpolate_sinc).

use crate::fft;

#[derive(Clone, Debug)]
pub struct Sound {
    pub xmin: f64,
    pub xmax: f64,
    pub dx: f64,
    /// Time of the first sample.
    pub x1: f64,
    pub z: Vec<f64>,
}

impl Sound {
    /// Equivalent of `Sound_createSimple` followed by filling in samples, as when Praat reads a file.
    pub fn from_samples(samples: Vec<f64>, sampling_frequency: f64) -> Self {
        let duration = samples.len() as f64 / sampling_frequency;
        Self {
            xmin: 0.0,
            xmax: duration,
            dx: 1.0 / sampling_frequency,
            x1: 0.5 / sampling_frequency,
            z: samples,
        }
    }

    /// `Sampled_indexToX` with a 1-based index.
    pub fn index_to_x(&self, index: i64) -> f64 {
        self.x1 + (index - 1) as f64 * self.dx
    }

    /// `Sampled_xToIndex` (1-based, real-valued).
    pub fn x_to_index(&self, x: f64) -> f64 {
        (x - self.x1) / self.dx + 1.0
    }

    /// `Sampled_xToLowIndex` (1-based).
    pub fn x_to_low_index(&self, x: f64) -> i64 {
        ((x - self.x1) / self.dx + 1.0).floor() as i64
    }
}

/// `Melder_iround` (ties go up).
pub fn melder_iround(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// `Melder_iroundUpToPowerOfTwo`.
pub fn round_up_to_power_of_two(n: usize) -> usize {
    if n == 0 { 1 } else { n.next_power_of_two() }
}

/// `Sound_preEmphasize_inplace`.
pub fn pre_emphasize_inplace(me: &mut Sound, cutoff_frequency: f64) {
    let factor = (-2.0 * std::f64::consts::PI * cutoff_frequency * me.dx).exp();
    if factor != 0.0 {
        for i in (1..me.z.len()).rev() {
            me.z[i] -= factor * me.z[i - 1];
        }
    }
}

/// `Sound_upsample` (factor 2, FFT-based).
pub fn upsample(me: &Sound) -> Sound {
    const ANTI_TURN_AROUND: usize = 1000;
    const FACTOR: usize = 2;
    let nx = me.z.len();
    let nfft = round_up_to_power_of_two(nx + ANTI_TURN_AROUND * 2);
    let new_dx = me.dx / FACTOR as f64;

    let mut data = vec![0.0f64; FACTOR * nfft];
    data[ANTI_TURN_AROUND..ANTI_TURN_AROUND + nx].copy_from_slice(&me.z);
    fft::forward_packed(&mut data[..nfft]);
    let imin = (nfft as f64 * 0.95) as usize; // (integer) truncation
    // Praat: for i = imin+1 .. nfft (1-based): data[i] *= (nfft - i) / (nfft - imin)
    for i in (imin + 1)..=nfft {
        data[i - 1] *= (nfft - i) as f64 / (nfft - imin) as f64;
    }
    data[1] = 0.0;
    fft::inverse_packed(&mut data);
    let factor = 1.0 / nfft as f64;
    let new_nx = nx * FACTOR;
    let z = (0..new_nx)
        .map(|i| data[i + FACTOR * ANTI_TURN_AROUND] * factor)
        .collect();
    Sound {
        xmin: me.xmin,
        xmax: me.xmax,
        dx: new_dx,
        x1: me.x1 - 0.5 * (me.dx - new_dx),
        z,
    }
}

/// `Sound_resample`.
pub fn resample(me: &Sound, sampling_frequency: f64, precision: i64) -> Sound {
    let upfactor = sampling_frequency * me.dx;
    if (upfactor - 2.0).abs() < 1e-6 {
        return upsample(me);
    }
    if (upfactor - 1.0).abs() < 1e-6 {
        return me.clone();
    }
    let number_of_samples = melder_iround((me.xmax - me.xmin) * sampling_frequency);
    assert!(number_of_samples >= 1, "The resampled Sound would have no samples.");
    let number_of_samples = number_of_samples as usize;

    let filtered;
    let src: &Sound = if upfactor < 1.0 {
        const ANTI_TURN_AROUND: usize = 1000;
        let nx = me.z.len();
        let nfft = round_up_to_power_of_two(nx + ANTI_TURN_AROUND * 2);
        let mut data = vec![0.0f64; nfft];
        data[ANTI_TURN_AROUND..ANTI_TURN_AROUND + nx].copy_from_slice(&me.z);
        fft::forward_packed(&mut data);
        // Praat: for i = floor(upfactor * nfft) .. nfft (1-based): data[i] = 0
        let from = (upfactor * nfft as f64).floor() as usize;
        for i in from.max(1)..=nfft {
            data[i - 1] = 0.0;
        }
        data[1] = 0.0;
        fft::inverse_packed(&mut data);
        let factor = 1.0 / nfft as f64;
        let z = (0..nx).map(|i| data[i + ANTI_TURN_AROUND] * factor).collect();
        filtered = Sound { z, ..me.clone() };
        &filtered
    } else {
        me
    };

    let mut thee = Sound {
        xmin: me.xmin,
        xmax: me.xmax,
        dx: 1.0 / sampling_frequency,
        x1: 0.5 * (me.xmin + me.xmax - (number_of_samples - 1) as f64 / sampling_frequency),
        z: vec![0.0; number_of_samples],
    };
    let src_nx = src.z.len() as i64;
    for i in 1..=number_of_samples as i64 {
        let x = thee.index_to_x(i);
        let index = src.x_to_index(x);
        thee.z[(i - 1) as usize] = if precision <= 1 {
            let left = index.floor() as i64;
            let fraction = index - left as f64;
            if left < 1 || left >= src_nx {
                0.0
            } else {
                (1.0 - fraction) * src.z[(left - 1) as usize] + fraction * src.z[left as usize]
            }
        } else {
            interpolate_sinc(&src.z, index, precision)
        };
    }
    thee
}

/// `NUM_interpolate_sinc` (raised-cosine window branch). `x` is a 1-based real index.
pub fn interpolate_sinc(y: &[f64], x: f64, max_depth: i64) -> f64 {
    use std::f64::consts::PI;
    let size = y.len() as i64;
    let midleft = x.floor() as i64;
    let midright = midleft + 1;
    let at = |i: i64| y[(i - 1) as usize];
    if size < 1 {
        return f64::NAN;
    }
    if x < 1.0 {
        return at(1);
    }
    if x > size as f64 {
        return at(size);
    }
    if x == midleft as f64 {
        return at(midleft);
    }
    let max_depth = max_depth.min(midright - 1).min(size - midleft);
    if max_depth <= 0 {
        return at(melder_iround(x));
    }
    if max_depth == 1 {
        return at(midleft) + (x - midleft as f64) * (at(midright) - at(midleft));
    }
    if max_depth == 2 {
        let yl = at(midleft);
        let yr = at(midright);
        let dyl = 0.5 * (yr - at(midleft - 1));
        let dyr = 0.5 * (at(midright + 1) - yl);
        let fil = x - midleft as f64;
        let fir = midright as f64 - x;
        return yl * fir + yr * fil - fil * fir * (0.5 * (dyr - dyl) + (fil - 0.5) * (dyl + dyr - 2.0 * (yr - yl)));
    }
    let left = midright - max_depth;
    let right = midleft + max_depth;
    let mut result = 0.0f64;
    {
        let left_depth = max_depth as f64 + 0.5;
        let step = PI / left_depth;
        let (sin_step, cos_step) = (step.sin(), step.cos());
        let mut left_phase = PI * (x - midleft as f64);
        let mut half_sin = 0.5 * left_phase.sin();
        let wp = left_phase / left_depth;
        let (mut sin_wp, mut cos_wp) = (wp.sin(), wp.cos());
        let mut ix = midleft;
        while ix >= left {
            let sw = half_sin / left_phase * (1.0 + cos_wp);
            result += at(ix) * sw;
            left_phase += PI;
            half_sin = -half_sin;
            let ns = cos_wp * sin_step + sin_wp * cos_step;
            let nc = cos_wp * cos_step - sin_wp * sin_step;
            sin_wp = ns;
            cos_wp = nc;
            ix -= 1;
        }
    }
    {
        let right_depth = max_depth as f64 + 0.5;
        let step = PI / right_depth;
        let (sin_step, cos_step) = (step.sin(), step.cos());
        let mut right_phase = PI * (midright as f64 - x);
        let mut half_sin = 0.5 * right_phase.sin();
        let wp = right_phase / right_depth;
        let (mut sin_wp, mut cos_wp) = (wp.sin(), wp.cos());
        for ix in midright..=right {
            let sw = half_sin / right_phase * (1.0 + cos_wp);
            result += at(ix) * sw;
            right_phase += PI;
            half_sin = -half_sin;
            let ns = cos_wp * sin_step + sin_wp * cos_step;
            let nc = cos_wp * cos_step - sin_wp * sin_step;
            sin_wp = ns;
            cos_wp = nc;
        }
    }
    result
}

/// Reads a mono WAV file the way Praat does (integer PCM scaled to [-1, 1)).
pub fn read_wav(path: impl AsRef<std::path::Path>) -> Result<Sound, hound::Error> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    if spec.channels != 1 {
        return Err(hound::Error::Unsupported);
    }
    let samples: Vec<f64> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f64;
            reader.samples::<i32>().map(|s| s.map(|v| v as f64 / scale)).collect::<Result<_, _>>()?
        }
        hound::SampleFormat::Float => reader.samples::<f32>().map(|s| s.map(|v| v as f64)).collect::<Result<_, _>>()?,
    };
    Ok(Sound::from_samples(samples, spec.sample_rate as f64))
}
