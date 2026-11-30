//! The setup wizard's password strength indicator (S1-02 `XuK9j`). Advice
//! for the Operator only; Studio enforces just the minimum length.

use crate::operator_access::MIN_PASSWORD_LENGTH;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Weak,
    Fair,
    Strong,
    VeryStrong,
}

impl Strength {
    /// How many of the four bars are lit.
    pub fn bars(self) -> usize {
        match self {
            Strength::Weak => 1,
            Strength::Fair => 2,
            Strength::Strong => 3,
            Strength::VeryStrong => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Strength::Weak => "lemah",
            Strength::Fair => "sedang",
            Strength::Strong => "kuat",
            Strength::VeryStrong => "sangat kuat",
        }
    }
}

/// Rates a password by length and variety. `None` while it is empty.
///
/// Below the minimum length, or with very few distinct characters, it is
/// weak. Otherwise it starts at fair and gains a level each for mixing at
/// least three kinds of character (lower, upper, digit, symbol) and for
/// being 16 characters or longer.
pub fn password_strength(password: &str) -> Option<Strength> {
    if password.is_empty() {
        return None;
    }
    let length = password.chars().count();
    let mut distinct: Vec<char> = password.chars().collect();
    distinct.sort_unstable();
    distinct.dedup();
    if length < MIN_PASSWORD_LENGTH || distinct.len() < 5 {
        return Some(Strength::Weak);
    }
    let kinds = [
        password.chars().any(char::is_lowercase),
        password.chars().any(char::is_uppercase),
        password.chars().any(|c| c.is_ascii_digit()),
        password.chars().any(|c| !c.is_alphanumeric()),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    let level = usize::from(kinds >= 3) + usize::from(length >= 16);
    Some(match level {
        0 => Strength::Fair,
        1 => Strength::Strong,
        _ => Strength::VeryStrong,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_passwords() {
        assert_eq!(password_strength(""), None);
        assert_eq!(password_strength("Ab1!"), Some(Strength::Weak));
        assert_eq!(password_strength("aaaaaaaaaaaaaaaa"), Some(Strength::Weak));
        assert_eq!(password_strength("kopitubrukenak"), Some(Strength::Fair));
        assert_eq!(password_strength("kopi-tubruk-26"), Some(Strength::Strong));
        assert_eq!(
            password_strength("kopitubrukenakbanget"),
            Some(Strength::Strong)
        );
        assert_eq!(
            password_strength("Kopi-Tubruk-2026!"),
            Some(Strength::VeryStrong)
        );
    }
}
