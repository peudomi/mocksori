//! Real FFT in Praat's packed layout (`NUMrealft`).
//!
//! Packed layout (1-based, n even):
//!   [1] = Re X0, [2] = Re X(n/2), [2k+1] = Re Xk, [2k+2] = Im Xk  for k = 1 .. n/2-1.
//! Forward uses the e^{-i} convention without scaling; inverse is unscaled as well
//! (Praat multiplies by 1/n afterwards).

use realfft::RealFftPlanner;
use realfft::num_complex::Complex;

pub fn forward_packed(data: &mut [f64]) {
    let n = data.len();
    if n <= 1 {
        return;
    }
    assert!(n % 2 == 0, "packed FFT needs an even length");
    let mut planner = RealFftPlanner::<f64>::new();
    let r2c = planner.plan_fft_forward(n);
    let mut input = data.to_vec();
    let mut spectrum = r2c.make_output_vec();
    r2c.process(&mut input, &mut spectrum).unwrap();
    data[0] = spectrum[0].re;
    data[1] = spectrum[n / 2].re;
    for k in 1..n / 2 {
        data[2 * k] = spectrum[k].re;
        data[2 * k + 1] = spectrum[k].im;
    }
}

pub fn inverse_packed(data: &mut [f64]) {
    let n = data.len();
    if n <= 1 {
        return;
    }
    assert!(n % 2 == 0, "packed FFT needs an even length");
    let mut planner = RealFftPlanner::<f64>::new();
    let c2r = planner.plan_fft_inverse(n);
    let mut spectrum = c2r.make_input_vec();
    spectrum[0] = Complex::new(data[0], 0.0);
    spectrum[n / 2] = Complex::new(data[1], 0.0);
    for k in 1..n / 2 {
        spectrum[k] = Complex::new(data[2 * k], data[2 * k + 1]);
    }
    c2r.process(&mut spectrum, data).unwrap();
}

/// Forward real FFT in raw FFTPACK layout (`NUMfft_forward`), n even:
///   [0] = Re X0, [2k-1] = Re Xk, [2k] = Im Xk for k = 1 .. n/2-1, [n-1] = Re X(n/2).
pub fn forward_fftpack(data: &mut [f64]) {
    let n = data.len();
    if n <= 1 {
        return;
    }
    assert!(n % 2 == 0, "FFTPACK layout helper needs an even length");
    let mut planner = RealFftPlanner::<f64>::new();
    let r2c = planner.plan_fft_forward(n);
    let mut input = data.to_vec();
    let mut spectrum = r2c.make_output_vec();
    r2c.process(&mut input, &mut spectrum).unwrap();
    data[0] = spectrum[0].re;
    for k in 1..n / 2 {
        data[2 * k - 1] = spectrum[k].re;
        data[2 * k] = spectrum[k].im;
    }
    data[n - 1] = spectrum[n / 2].re;
}

/// Unscaled backward real FFT from raw FFTPACK layout (`NUMfft_backward`).
pub fn backward_fftpack(data: &mut [f64]) {
    let n = data.len();
    if n <= 1 {
        return;
    }
    assert!(n % 2 == 0, "FFTPACK layout helper needs an even length");
    let mut planner = RealFftPlanner::<f64>::new();
    let c2r = planner.plan_fft_inverse(n);
    let mut spectrum = c2r.make_input_vec();
    spectrum[0] = Complex::new(data[0], 0.0);
    for k in 1..n / 2 {
        spectrum[k] = Complex::new(data[2 * k - 1], data[2 * k]);
    }
    spectrum[n / 2] = Complex::new(data[n - 1], 0.0);
    c2r.process(&mut spectrum, data).unwrap();
}
