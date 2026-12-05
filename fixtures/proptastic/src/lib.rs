//! Functions checked only by proptastic's properties, which the tests reach through `testkit`, a
//! crate that wraps proptastic. A property draws its inputs from the seed mutastic gives it, so a
//! mutant only some inputs catch is caught in every run or in none.

/// The list in reverse order.
pub fn reversed(xs: &[i32]) -> Vec<i32> {
    let mut out = Vec::with_capacity(xs.len());
    for &x in xs.iter().rev() {
        out.push(x);
    }
    out
}

/// The list in ascending order, by insertion.
pub fn sorted(xs: &[i32]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::with_capacity(xs.len());
    for &x in xs {
        let mut at = out.len();
        while at > 0 && out[at - 1] > x {
            at -= 1;
        }
        out.insert(at, x);
    }
    out
}

/// Whether someone of `age` is an adult: 18 or older.
pub fn is_adult(age: i32) -> bool {
    age >= 18
}

/// Whether someone of `age` is a teenager: 13 to 19.
pub fn is_teen(age: i32) -> bool {
    age >= 13 && age <= 19
}

#[cfg(test)]
mod props {
    use super::*;
    use testkit::{for_all, integers, lists};

    #[test]
    fn reverses_twice() {
        for_all(lists(integers::<i32>())).check(|xs| assert_eq!(reversed(&reversed(&xs)), xs));
    }

    #[test]
    fn sorts_as_std_does() {
        for_all(lists(integers::<i32>())).check(|xs| {
            let mut expected = xs.clone();
            expected.sort();
            assert_eq!(sorted(&xs), expected);
        });
    }

    #[test]
    fn adults_are_eighteen_or_over() {
        for_all(integers::<i32>().at_least(0).at_most(120))
            .check(|age| assert_eq!(is_adult(age), age >= 18));
    }

    /// A test of what proptastic shrinks a failure to, as proptastic's own tests are: the
    /// smallest list that breaks "no list of ages holds a teenager" is one age of 13. Only
    /// shrinking finds it, so with shrinking off this test fails whatever the code does.
    #[test]
    fn the_youngest_teen_is_thirteen() {
        let failure = std::panic::catch_unwind(|| {
            for_all(lists(integers::<i32>().at_least(0).at_most(120)))
                .check(|ages| assert!(!ages.iter().any(|&age| is_teen(age))));
        })
        .expect_err("someone is a teenager");
        let said = failure.downcast_ref::<String>().cloned().unwrap_or_default();
        let thirteen = said.lines().any(|line| {
            let fact = line.trim_start();
            let fact = fact.strip_prefix("shrunk ").unwrap_or(fact);
            fact.strip_prefix("counterexample: ")
                .and_then(|input| input.split_once(" = "))
                .is_some_and(|(_, value)| value == "[13]")
        });
        assert!(thirteen, "{said}");
    }
}
