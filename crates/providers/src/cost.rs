//! Money as providers charge it: fractions of a cent add up over many calls.

/// An amount in US dollars, kept in millionths of a dollar ("micros").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Cost {
    micros: i64,
}

impl Cost {
    pub const ZERO: Cost = Cost { micros: 0 };

    pub const fn from_micros(micros: i64) -> Self {
        Self { micros }
    }

    pub const fn from_cents(cents: i64) -> Self {
        Self {
            micros: cents * 10_000,
        }
    }

    pub const fn micros(self) -> i64 {
        self.micros
    }

    /// Whole cents, rounded half away from zero.
    pub const fn cents_rounded(self) -> i64 {
        let half = if self.micros < 0 { -5_000 } else { 5_000 };
        (self.micros + half) / 10_000
    }

    pub const fn is_zero(self) -> bool {
        self.micros == 0
    }
}

impl std::ops::Add for Cost {
    type Output = Cost;

    fn add(self, other: Cost) -> Cost {
        Cost::from_micros(self.micros + other.micros)
    }
}

impl std::ops::AddAssign for Cost {
    fn add_assign(&mut self, other: Cost) {
        self.micros += other.micros;
    }
}

impl std::ops::Mul<i64> for Cost {
    type Output = Cost;

    fn mul(self, times: i64) -> Cost {
        Cost::from_micros(self.micros * times)
    }
}

impl std::iter::Sum for Cost {
    fn sum<I: Iterator<Item = Cost>>(iter: I) -> Cost {
        iter.fold(Cost::ZERO, |total, cost| total + cost)
    }
}

impl std::fmt::Display for Cost {
    /// `$0.84`: dollars, rounded to whole cents.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cents = self.cents_rounded();
        let sign = if cents < 0 { "-" } else { "" };
        let cents = cents.unsigned_abs();
        write!(f, "{sign}${}.{:02}", cents / 100, cents % 100)
    }
}

#[cfg(test)]
mod tests {
    use super::Cost;

    #[test]
    fn displays_whole_cents() {
        assert_eq!(Cost::from_micros(835_000).to_string(), "$0.84");
        assert_eq!(Cost::from_cents(300).to_string(), "$3.00");
        assert_eq!(Cost::ZERO.to_string(), "$0.00");
    }
}
