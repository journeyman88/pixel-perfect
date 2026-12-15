// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Exact integer arithmetic: divisors, multiples and reduced fractions.

/// Greatest common divisor.
pub fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `ticks / clock` reduced to lowest terms, as `(numerator, denominator)`.
pub fn reduced(ticks: u64, clock: u64) -> (u64, u64) {
    let g = gcd(u128::from(ticks), u128::from(clock)) as u64;
    (ticks / g, clock / g)
}

/// Least common multiple, `None` on overflow of `u64`.
pub fn lcm(a: u64, b: u64) -> Option<u64> {
    if a == 0 || b == 0 {
        return Some(0);
    }
    let (a, b) = (u128::from(a), u128::from(b));
    u64::try_from(a / gcd(a, b) * b).ok()
}

/// Least common multiple of all values (1 for none), `None` on overflow.
pub fn lcm_all(values: impl IntoIterator<Item = u64>) -> Option<u64> {
    values.into_iter().try_fold(1, lcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lcm_overflow_is_none() {
        assert_eq!(lcm(u64::MAX, u64::MAX - 1), None);
        assert_eq!(lcm_all([12, 8]), Some(24));
        assert_eq!(lcm_all([]), Some(1));
    }
}
