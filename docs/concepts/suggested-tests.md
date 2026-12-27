# Suggested tests

Each missed mutant shows the whole numbers its covering tests passed to its function (`inputs seen:
total = 50, 250`), so what they never tried is plain. For many, mutastic also writes the test that
would catch it, found by running your code:

<!-- output: concepts/suggested-test -->
```text
  ✗ MISSED  no test checks late_fee() at days_late == 7
   ┌─ src/lib.rs:7
   │
 6 │     pub fn late_fee(days_late: i64) -> i64 {
 7 │         if days_late <= 7 {
   │                      ^^ <= changed to <
 8 │             return 0;
   │
   = mutant  - if days_late <= 7 {
             + if days_late < 7 {
   = operator  mutastic/boundary · https://docs.mutastic.io/rust/operators/conditions/#boundary
   = note: every test calls late_fee() away from the boundary
           inputs seen: 2, 20 (none is 7)
           covered by rates::tests::late_fees_accrue_after_a_week (its 1 covering test still passes)
   = help: test late_fee() with days_late = 7 and assert the result

           // in mod rates::tests
           #[test]
           fn late_fee_at_the_days_late_edge() {
               assert_eq!(late_fee(7), 0); // today 0 · with this mutant 5
           }
           check today's value is the one you intend: the test pins what the code does now

   done when  mutastic verify m416bb0e1 fixtures/suggestions passes
   reproduce  mutastic run --only=m416bb0e1 fixtures/suggestions
   or ignore  mutastic ignore m416bb0e1 --reason="<why>" fixtures/suggestions
```

## How it's found

mutastic calls the function with candidate inputs, first as it is and then with the mutant in, and
keeps the first input where the two give different results. The constants on the changed line, and
one either side of each, come first, then the values the tests passed, then a few small numbers. The
value the test asserts is what the call gave today, and the comment says what it gave with the
mutant: a value, `panics`, or `doesn't return`. Neither is guessed. Both come from running the code.

The calls run in mutastic's copy of your crate, in a test it builds beside the function, in a
process of its own with a time limit. `--no-suggestions` turns the search off, so nothing of yours
runs outside your tests.

## Which functions get one

A suggestion is written only where mutastic can be sure it compiles and means what it says:

- **The call:** a free function, an associated function, or a method of an inherent `impl`, whose
  parameters are all whole numbers (`i32`, `u64`, `usize` and the rest).
- **The receiver,** for a method: made with whole numbers too, by the type's own `new`, or, when
  the type has no `new`, a struct literal of its fields, which must all be whole numbers.
- **The result:** something a test can write as a literal: a whole number, a `bool`, a `char`, a
  `String` or a `&str`.

Generic functions, trait methods, `impl Trait` and `dyn` parameters, `async` and `unsafe`
functions, and code near unsafe code get none: a guess would be worse than nothing. Nor does a
function that answers the same call two ways, because it reads the clock, a random number or state
another call changed. Each call is made twice, and any difference means no suggestion; the input
a suggestion is for is called again, seven times a millisecond apart, as the code is and with the
mutant in, and the suggestion is kept only when every answer is the same as before.

## Code no test reaches

A missed mutant's test starts from the tests that reach it. Code no test reaches has none, so it
gets a starting point instead: under `Not covered`, `try:` and an assertion to start a function's
first test with (`start with:` in `--format=agent`, one for each call found, up to ten). It's found
the same way, by calling the function as it is and with one of its mutants in, so the value it
asserts is what the code gave, and the test it starts catches that mutant.

<!-- from: fixtures/unreached/src/lib.rs -->
```rust
/// What a parcel costs to send: 4 up to a kilo, then 2 more for each kilo started.
pub fn postage(grams: u32) -> u32 {
    if grams <= 1000 {
        return 4;
    }
    4 + grams.div_ceil(1000) * 2 - 2
}
```

<!-- output: concepts/starting-point -->
```text
 Not covered (no test reaches these lines)
   ○ src/lib.rs:6-9 postage() (8 mutants)
   ○ src/lib.rs:14 too_heavy() (3 mutants)
   ○ src/lib.rs:20 zone() (3 mutants)
   ○ src/lib.rs:25 label() (1 mutant)
   ○ src/lib.rs:42 discount() (1 mutant)
     try: assert_eq!(super::postage(1001), 6);
```

The assertion is written for the test module beside the function, as a suggested test is: with
`super::` here, where the crate's root has no test module yet. `zone()` and `label()` get none.
`zone()` is the crate's own, so only its callers give it inputs, and a test of it alone might
test what can't happen; `label()` takes text, which mutastic doesn't make up. And where no input
tried reaches the line, or none tells the code from its mutant, there's nothing to say: no
assertion is better than one that's guessed.

## Where it goes

The test goes in the test module beside the function, `mod tests` with `use super::*;` as `cargo
new` writes it, with a number added to its name if the module already has a test by that name.
The name says where the input sits, not its value, which goes stale when the spec moves: the number
stays in the call. For a call of one argument, a zero or negative input says so,
`fee_when_amount_is_zero`; otherwise, at the edge of the literal the condition compares it with,
or one either side, by the parameter's name: `discount_at_the_total_edge` for 100 in
`total >= 100`, `discount_just_below_the_total_edge` for 99. Anything else is named for its
arguments, `postage_with_kilos_3`, as is a call of more than one. When the module has no `use super::*;`, the call is written
with `super::`. When there's no test module, the card says where a new one goes, and the call is
written with `super::` too. When the first covering test in the module is in a module nested in it,
`tests::taxes::touches_tax`, the test goes beside that one, `// in mod tests::taxes`, as the Java
edition puts it in a nested test class; the call is written with the path it needs from there.

A value the source names is said its way, and names the test. A `const` in the function's file
that the comparison reads (whose value is among the inputs tried) is passed by name, its value in
the comment:

```text
#[test]
fn discount_at_free_from() {
    assert_eq!(discount(FREE_FROM), 10); // FREE_FROM = 100 · today 10 · with this mutant 0
}
```

A field the receiver is made with, of the parameter's type and passed the same value, is one
`let`, passed to both (`is_free_at_free_from`). Otherwise a receiver's values are named by its
fields or `new`'s parameters: `open_on_with_day_5_for_start_5_and_end_10`.

The test pins what the code does today. Check that's what it should do before you keep it: when
today's value is wrong, the test is still the one to write, with the value it should be.

`--format=agent` gives the same test under `test to add in`, and `--format=jsonl` gives it as the
event's `suggestedTest`: where it goes, its name, its code, the call, and both values.
