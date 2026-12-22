//! The maths the engine takes from JavaScript. `Source` picks where `sin` … `pow` come from, so the spike can
//! compare both against V8; `hypot` and `round` follow V8's own definitions.

/// Where the transcendental functions come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Rust `std`: the operating system's maths library.
    Std,
    /// The `libm` crate: a Rust port of musl's (fdlibm-derived) functions.
    Libm,
}

impl Source {
    pub fn sin(self, x: f64) -> f64 {
        match self {
            Self::Std => x.sin(),
            Self::Libm => libm::sin(x),
        }
    }
    pub fn cos(self, x: f64) -> f64 {
        match self {
            Self::Std => x.cos(),
            Self::Libm => libm::cos(x),
        }
    }
    pub fn tan(self, x: f64) -> f64 {
        match self {
            Self::Std => x.tan(),
            Self::Libm => libm::tan(x),
        }
    }
    pub fn atan2(self, y: f64, x: f64) -> f64 {
        match self {
            Self::Std => y.atan2(x),
            Self::Libm => libm::atan2(y, x),
        }
    }
    pub fn exp(self, x: f64) -> f64 {
        match self {
            Self::Std => x.exp(),
            Self::Libm => libm::exp(x),
        }
    }
    pub fn ln(self, x: f64) -> f64 {
        match self {
            Self::Std => x.ln(),
            Self::Libm => libm::log(x),
        }
    }
    pub fn pow(self, x: f64, y: f64) -> f64 {
        match self {
            Self::Std => x.powf(y),
            Self::Libm => libm::pow(x, y),
        }
    }
}

/// `Math.hypot` of two numbers as V8 computes it (builtins `math.tq`): scaled by the larger magnitude, summed
/// with Kahan compensation. The C library's `hypot` differs from it in the last bit.
pub fn hypot(x: f64, y: f64) -> f64 {
    let (a, b) = (x.abs(), y.abs());
    // Infinity wins over NaN, as in JavaScript
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let max = a.max(b);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// `Math.round`: half goes up (-2.5 → -2), unlike `f64::round`.
pub fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}
