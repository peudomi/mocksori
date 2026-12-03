//! Extended-precision scalar used where Praat computes in `long double` (80-bit x87 on Linux/x86-64).
//!
//! We use double-double arithmetic (~106-bit mantissa). This is slightly MORE precise than
//! x87 extended (64-bit mantissa), so results are not bit-identical, but rounding behaviour in
//! ill-conditioned frames gets much closer to Praat than plain f64.

use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Xf {
    hi: f64,
    lo: f64,
}

#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let err = (a - (s - bb)) + (b - bb);
    (s, err)
}

#[inline]
fn quick_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    (s, b - (s - a))
}

#[inline]
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    (p, a.mul_add(b, -p))
}

impl Xf {
    pub const ZERO: Xf = Xf { hi: 0.0, lo: 0.0 };

    #[inline]
    pub fn new(x: f64) -> Self {
        Xf { hi: x, lo: 0.0 }
    }

    /// Rounds to f64, as a `(double)` cast of a long double does.
    #[inline]
    pub fn to_f64(self) -> f64 {
        self.hi + self.lo
    }
}

impl From<f64> for Xf {
    fn from(x: f64) -> Self {
        Xf::new(x)
    }
}

impl Add for Xf {
    type Output = Xf;
    #[inline]
    fn add(self, o: Xf) -> Xf {
        let (s, e) = two_sum(self.hi, o.hi);
        let (t, f) = two_sum(self.lo, o.lo);
        let (s, e) = quick_two_sum(s, e + t);
        let (hi, lo) = quick_two_sum(s, e + f);
        Xf { hi, lo }
    }
}

impl Neg for Xf {
    type Output = Xf;
    #[inline]
    fn neg(self) -> Xf {
        Xf { hi: -self.hi, lo: -self.lo }
    }
}

impl Sub for Xf {
    type Output = Xf;
    #[inline]
    fn sub(self, o: Xf) -> Xf {
        self + (-o)
    }
}

impl Mul for Xf {
    type Output = Xf;
    #[inline]
    fn mul(self, o: Xf) -> Xf {
        let (p, e) = two_prod(self.hi, o.hi);
        let e = e + (self.hi * o.lo + self.lo * o.hi);
        let (hi, lo) = quick_two_sum(p, e);
        Xf { hi, lo }
    }
}

impl Div for Xf {
    type Output = Xf;
    #[inline]
    fn div(self, o: Xf) -> Xf {
        let q1 = self.hi / o.hi;
        let r = self - o * Xf::new(q1);
        let q2 = r.hi / o.hi;
        let r = r - o * Xf::new(q2);
        let q3 = r.hi / o.hi;
        let (hi, lo) = quick_two_sum(q1, q2);
        Xf { hi, lo } + Xf::new(q3)
    }
}

impl AddAssign for Xf {
    #[inline]
    fn add_assign(&mut self, o: Xf) {
        *self = *self + o;
    }
}

impl MulAssign for Xf {
    #[inline]
    fn mul_assign(&mut self, o: Xf) {
        *self = *self * o;
    }
}
