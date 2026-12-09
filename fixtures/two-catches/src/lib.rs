//! Two tests that catch the same mutant, failing differently: with `-` for `+`,
//! `one_more_in_is_one_more_out` fails its assertion and `zero_changes_nothing` overflows. The
//! catch is the first's, and every field of it describes that test's failure, never the other's.

pub fn add(a: u64, b: u64) -> u64 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_more_in_is_one_more_out() {
        assert_eq!(add(10, 1), add(10, 0) + 1);
    }

    #[test]
    fn zero_changes_nothing() {
        assert_eq!(add(0, 7), 7);
    }
}
