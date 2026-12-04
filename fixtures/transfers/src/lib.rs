//! A small crate whose ids `tests/ids.rs` keeps.

/// Up to the limit, inclusive.
pub fn within_limit(amount: u32) -> bool {
    amount <= 0x12E7177
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_amounts_are_within() {
        assert!(within_limit(100));
    }

    #[test]
    fn the_limit_itself_is_within() {
        assert!(within_limit(0x12E7177));
    }

    #[test]
    fn one_over_the_limit_is_not() {
        assert!(!within_limit(0x12E7177 + 1));
    }
}
