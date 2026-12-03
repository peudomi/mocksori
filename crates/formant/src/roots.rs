//! Polynomial root finding as in dwsys/Roots.cpp:
//! eigenvalues of the companion (upper Hessenberg) matrix, then Newton-Raphson polishing.
//!
//! Praat calls LAPACK dhseqr; we use nalgebra's real Schur decomposition. The eigenvalue order
//! may differ, but every root is polished against the polynomial afterwards, so the values agree
//! to within rounding.

use crate::xf::Xf;
use nalgebra::DMatrix;
use realfft::num_complex::Complex64;

/// `NUMlapack_dlamch_("Epsilon")`: relative machine precision.
const LAPACK_EPS: f64 = f64::EPSILON * 0.5;

/// `coefficients` are in ascending powers: c[0] + c[1] x + ... + c[n] x^n.
pub fn polynomial_to_roots(c: &[f64]) -> Vec<Complex64> {
    let np1 = c.len();
    let n = np1 - 1;
    assert!(n > 0, "Cannot find roots of a constant function.");
    let mut h = DMatrix::<f64>::zeros(n, n);
    // Praat: uh_CM[irow][n] = -c[irow]/c[np1]; uh_CM[irow][irow-1] = 1 (1-based, row/column).
    for irow in 0..n {
        h[(irow, n - 1)] = -(c[irow] / c[n]);
        if irow >= 1 {
            h[(irow, irow - 1)] = 1.0;
        }
    }
    let eig = h.complex_eigenvalues();
    let mut roots: Vec<Complex64> = eig.iter().map(|z| Complex64::new(z.re, z.im)).collect();
    polish(&mut roots, c);
    roots
}

/// `Roots_fixIntoUnitCircle`.
pub fn fix_into_unit_circle(roots: &mut [Complex64]) {
    let one = Complex64::new(1.0, 0.0);
    for z in roots.iter_mut() {
        if z.norm() > 1.0 {
            *z = one / z.conj();
        }
    }
}

/// `Polynomial_evaluateWithDerivative_z` (evaluated in `long double` in Praat).
fn eval_with_derivative_z(c: &[f64], z: Complex64) -> (Complex64, Complex64) {
    let nc = c.len();
    let (x, y) = (Xf::new(z.re), Xf::new(z.im));
    let mut pr = Xf::new(c[nc - 1]);
    let mut pi = Xf::ZERO;
    let mut dpr = Xf::ZERO;
    let mut dpi = Xf::ZERO;
    for i in (0..nc - 1).rev() {
        let mut tr = dpr;
        dpr = dpr * x - dpi * y + pr;
        dpi = tr * y + dpi * x + pi;
        tr = pr;
        pr = pr * x - pi * y + Xf::new(c[i]);
        pi = tr * y + pi * x;
    }
    (
        Complex64::new(pr.to_f64(), pi.to_f64()),
        Complex64::new(dpr.to_f64(), dpi.to_f64()),
    )
}

/// `Polynomial_evaluateWithDerivative` (real argument, `long double` in Praat).
fn eval_with_derivative(c: &[f64], x: f64) -> (f64, f64) {
    let nc = c.len();
    let xx = Xf::new(x);
    let mut p = Xf::new(c[nc - 1]);
    let mut dp = Xf::ZERO;
    for i in (0..nc - 1).rev() {
        dp = dp * xx + p;
        p = p * xx + Xf::new(c[i]);
    }
    (p.to_f64(), dp.to_f64())
}

fn polish_complex(c: &[f64], root: &mut Complex64, maxit: usize) {
    let mut zbest = *root;
    let mut ymin = 1e308f64;
    for _ in 0..maxit {
        let (y, dy) = eval_with_derivative_z(c, *root);
        let fabsy = y.norm();
        if fabsy > ymin || (fabsy - ymin).abs() < LAPACK_EPS {
            *root = zbest;
            return;
        }
        ymin = fabsy;
        zbest = *root;
        if dy.norm() == 0.0 {
            return;
        }
        *root -= y / dy;
    }
}

fn polish_real(c: &[f64], mut x: f64, maxit: usize) -> f64 {
    let mut xbest = x;
    let mut ymin = 1e308f64;
    for _ in 0..maxit {
        let (y, dy) = eval_with_derivative(c, x);
        let fabsy = y.abs();
        if fabsy > ymin || (fabsy - ymin).abs() < LAPACK_EPS {
            return xbest;
        }
        ymin = fabsy;
        xbest = x;
        if dy == 0.0 {
            return x;
        }
        x -= y / dy;
    }
    x
}

/// `Roots_Polynomial_polish`.
fn polish(roots: &mut [Complex64], c: &[f64]) {
    const MAXIT: usize = 80;
    let n = roots.len();
    let mut i = 0;
    while i < n {
        let (re, im) = (roots[i].re, roots[i].im);
        if im != 0.0 {
            polish_complex(c, &mut roots[i], MAXIT);
            if i + 1 < n && im == -roots[i + 1].im && re == roots[i + 1].re {
                roots[i + 1] = roots[i].conj();
                i += 1;
            }
        } else {
            roots[i].re = polish_real(c, roots[i].re, MAXIT);
        }
        i += 1;
    }
}
