//! `VECburg` from dwsys/NUM2.cpp (Childers 1978, Modern Spectrum Analysis, pp. 252-255).
//!
//! Praat accumulates some sums in `long double` (80-bit on x86). We mirror exactly which
//! quantities are extended (`p`, `xms`, `num`, `denum`) using the double-double type `Xf`;
//! products of two doubles are still rounded to double first, as in the C++ code.

use crate::xf::Xf;

/// Fills `a` (length m) with prediction coefficients and returns the mean squared error.
pub fn vec_burg(a: &mut [f64], x: &[f64]) -> f64 {
    let n = x.len();
    let m = a.len();
    a.fill(0.0);
    if n <= 2 {
        a[0] = -1.0;
        return if n == 2 { 0.5 * (x[0] * x[0] + x[1] * x[1]) } else { x[0] * x[0] };
    }

    // 1-based buffers to keep the indexing identical to Praat.
    let mut b1 = vec![0.0f64; n + 1];
    let mut b2 = vec![0.0f64; n + 1];
    let mut aa = vec![0.0f64; m + 1];
    let mut ar = vec![0.0f64; m + 1]; // a[1..m]
    let xs = |j: usize| x[j - 1];

    let mut p = Xf::ZERO;
    for j in 1..=n {
        p += Xf::new(xs(j) * xs(j));
    }
    let mut xms = p / Xf::new(n as f64);
    if xms.to_f64() <= 0.0 {
        return xms.to_f64();
    }

    b1[1] = xs(1);
    b2[n - 1] = xs(n);
    for j in 2..=n - 1 {
        b1[j] = xs(j);
        b2[j - 1] = xs(j);
    }

    for i in 1..=m {
        let mut num = Xf::ZERO;
        let mut denum = Xf::ZERO;
        for j in 1..=n - i {
            num += Xf::new(b1[j] * b2[j]);
            denum += Xf::new(b1[j] * b1[j] + b2[j] * b2[j]);
        }
        if denum.to_f64() <= 0.0 {
            a.copy_from_slice(&ar[1..]);
            return 0.0;
        }
        ar[i] = (Xf::new(2.0) * num / denum).to_f64();
        xms *= Xf::new(1.0 - ar[i] * ar[i]);
        for j in 1..i {
            ar[j] = aa[j] - ar[i] * aa[i - j];
        }
        if i < m {
            aa[1..=i].copy_from_slice(&ar[1..=i]);
            for j in 1..=n - i - 1 {
                b1[j] -= aa[i] * b2[j];
                b2[j] = b2[j + 1] - aa[i] * b1[j + 1];
            }
        }
    }
    a.copy_from_slice(&ar[1..]);
    xms.to_f64()
}
