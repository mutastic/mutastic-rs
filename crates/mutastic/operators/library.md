# Library methods

Operators that swap a method from std for its counterpart, or change a string or a pattern the code
holds. They ask whether your tests would notice the wrong end, the wrong direction, or the wrong
text.

| Operator | Changes | Set |
|---|---|---|
| [`library/swap-string`](#swap-string) | `starts_with` and `ends_with`, `to_uppercase` and `to_lowercase`, `trim_start` and `trim_end`, `strip_prefix` and `strip_suffix` | defaults |
| [`library/swap-math`](#swap-math) | `min` and `max`, `floor` and `ceil` | defaults |
| [`library/swap-index-of`](#swap-index-of) | `find` and `rfind`, `position` and `rposition`, `split_once` and `rsplit_once` | stronger |
| [`library/reverse-ordering`](#reverse-ordering) | `a.cmp(&b)` to `b.cmp(&a)`; `.reverse()` left out | stronger |
| [`library/swap-ends`](#swap-ends) | `first` and `last`, `front` and `back`, and a `BTreeMap`'s and a `BTreeSet`'s ends | stronger |
| [`mutastic/string-constant`](#string-constant) | a string to `""`, and `""` to `"mutastic"` | stronger |
| [`mutastic/regex-constant`](#regex-constant) | a regular expression to one that differs and still compiles | extended |
| [`bigdecimal/remove-step`](#remove-step) | `round_dp(2)` and the like, left out | extended |

The cards come from `mutastic run fixtures/operators` with these operators, on `src/library.rs`,
but for regex constant's and remove step's.

## Swap string

`library/swap-string`, in the defaults. A `str` method becomes its counterpart: `starts_with` and
`ends_with`, `to_uppercase` and `to_lowercase` (and their ASCII forms), `trim_start` and `trim_end`
(and their `_matches` forms), `strip_prefix` and `strip_suffix`.

**The bug it stands for:** the method next to the one you meant. They take the same arguments, the
compiler can't tell them apart, and on the text tests usually pick they give the same answer. It
costs in parsing and normalising: a prefix check that's really a suffix check.

<!-- from: fixtures/operators/src/library.rs -->
```rust
pub fn is_comment(line: &str) -> bool {
    line.starts_with('#')
}
```

<!-- from: fixtures/operators/src/library.rs -->
```rust
#[test]
fn plain_lines_are_not_comments() {
    assert!(!is_comment("hello"));
}
```

<!-- output: operators/library/swap-string -->
```text
  ✗ MISSED  tests pass even when starts_with becomes ends_with in is_comment()
   ┌─ src/library.rs:4
   │
 3 │ pub fn is_comment(line: &str) -> bool {
 4 │     line.starts_with('#')
   │          ^^^^^^^^^^^ starts_with changed to ends_with
 5 │ }
   │
   = mutant  - line.starts_with('#')
             + line.ends_with('#')
   = operator  library/swap-string · https://docs.mutastic.io/rust/operators/library/#swap-string
   = note: covered by library::tests::plain_lines_are_not_comments (its 1 covering test still passes)
   = help: use inputs where starts_with and ends_with give different results, and assert what is_comment() does

   done when  mutastic verify m739423e6 fixtures/operators passes
   reproduce  mutastic run --only=m739423e6 fixtures/operators
   or ignore  mutastic ignore m739423e6 --reason="<why>" fixtures/operators
```

**The test that catches it:** text with what's looked for at one end only.

<!-- added to: fixtures/operators/src/library.rs -->
```rust
#[test]
fn a_comment_starts_with_the_hash() {
    assert!(is_comment("# a note"));
}
```

**Edition notes:** the Java edition has this operator too, `library/swap-string`, for `startsWith`
and `endsWith` and the like.

## Swap math

`library/swap-math`, in the defaults. `a.min(b)` and `a.max(b)` swap, as do `cmp::min` and
`cmp::max`, `min_by` and `max_by` (and their `_key` forms), and `floor` and `ceil`.

**The bug it stands for:** `min` where `max` was meant, a limit that's a floor instead of a ceiling,
or rounding the wrong way. Each reads right at a glance, and tests whose values are all on one side
of the limit can't tell.

<!-- from: fixtures/operators/src/library.rs -->
```rust
/// Never more than half off.
pub fn capped_discount(percent: u32) -> u32 {
    percent.min(50)
}
```

<!-- from: fixtures/operators/src/library.rs -->
```rust
#[test]
fn half_off_at_most() {
    assert_eq!(capped_discount(50), 50);
}
```

At exactly the cap, `min` and `max` agree:

<!-- output: operators/library/swap-math -->
```text
  ✗ MISSED  tests pass even when min becomes max in capped_discount()
    ┌─ src/library.rs:9
    │
  8 │ pub fn capped_discount(percent: u32) -> u32 {
  9 │     percent.min(50)
    │             ^^^ min changed to max
 10 │ }
    │
    = mutant  - percent.min(50)
              + percent.max(50)
    = operator  library/swap-math · https://docs.mutastic.io/rust/operators/library/#swap-math
    = note: inputs seen: percent = 50
            covered by library::tests::half_off_at_most (its 1 covering test still passes)
    = help: use inputs where min and max give different results, and assert what capped_discount() does

            // in mod library::tests
            #[test]
            fn capped_discount_with_percent_49() {
                assert_eq!(capped_discount(49), 49); // today 49 · with this mutant 50
            }
            check today's value is the one you intend: the test pins what the code does now

    done when  mutastic verify m5bb85f22 fixtures/operators passes
    reproduce  mutastic run --only=m5bb85f22 fixtures/operators
    or ignore  mutastic ignore m5bb85f22 --reason="<why>" fixtures/operators
```

**The test that catches it:** one on the side the code guards against.

<!-- added to: fixtures/operators/src/library.rs -->
```rust
#[test]
fn more_than_half_is_capped() {
    assert_eq!(capped_discount(80), 50);
}
```

**Edition notes:** the Java edition has this operator too, `library/swap-math`, for `Math.min` and
`Math.max`, `floor` and `ceil`, and a stream's and a collection's `min` and `max`.

## Swap index of

`library/swap-index-of`, in the `stronger` set. A search from one end becomes the search from the
other: `find` and `rfind`, `position` and `rposition`, `split_once` and `rsplit_once`,
`match_indices` and `rmatch_indices`.

**The bug it stands for:** the first match where the last was meant. On text with one match they
agree, and that's the text tests usually have. It costs in taking text apart: an extension taken
from the first dot.

<!-- from: fixtures/operators/src/library.rs -->
```rust
pub fn extension(file: &str) -> Option<&str> {
    file.find('.').map(|dot| &file[dot + 1..])
}
```

<!-- from: fixtures/operators/src/library.rs -->
```rust
#[test]
fn a_text_file() {
    assert_eq!(extension("notes.txt"), Some("txt"));
}
```

With one dot in the name, both ends find the same one. A test of `archive.tar.gz` would tell them
apart:

<!-- output: operators/library/swap-index-of -->
```text
  ✗ MISSED  tests pass even when find becomes rfind in extension()
    ┌─ src/library.rs:13
    │
 12 │ pub fn extension(file: &str) -> Option<&str> {
 13 │     file.find('.').map(|dot| &file[dot + 1..])
    │          ^^^^ find changed to rfind
 14 │ }
    │
    = mutant  - file.find('.').map(|dot| &file[dot + 1..])
              + file.rfind('.').map(|dot| &file[dot + 1..])
    = operator  library/swap-index-of · https://docs.mutastic.io/rust/operators/library/#swap-index-of
    = note: covered by library::tests::a_text_file (its 1 covering test still passes)
    = help: use inputs where find and rfind give different results, and assert what extension() does

    done when  mutastic verify m1c9a050a fixtures/operators passes
    reproduce  mutastic run --only=m1c9a050a fixtures/operators
    or ignore  mutastic ignore m1c9a050a --reason="<why>" fixtures/operators
```

**The test that catches it:** one where what's searched for appears twice.

<!-- added to: fixtures/operators/src/library.rs -->
```rust
#[test]
fn an_archive() {
    assert_eq!(extension("backup.tar.gz"), Some("tar.gz"));
}
```

**Edition notes:** the Java edition has this operator too, `library/swap-index-of`, for `indexOf`
and `lastIndexOf`.

## Reverse ordering

`library/reverse-ordering`, in the `stronger` set. A comparison of two values
turns round, `a.cmp(&b)` becoming `b.cmp(&a)` (and `partial_cmp` too), and a `.reverse()` on an
ordering is left out. It goes unnoticed when no test checks the order something is sorted in.

**The bug it stands for:** a sort the wrong way round: newest first where oldest was meant, a
ranking upside down. Tests with input already in order, or that only count what comes back, can't
tell.

<!-- from: fixtures/operators/src/library.rs -->
```rust
pub fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort_by(|a, b| a.cmp(b));
    names
}
```

<!-- from: fixtures/operators/src/library.rs -->
```rust
#[test]
fn sorting_keeps_every_name() {
    let names = vec!["cy".to_string(), "al".to_string(), "bo".to_string()];
    assert_eq!(sorted(names).len(), 3);
}
```

<!-- output: operators/library/reverse-ordering -->
```text
  ✗ MISSED  tests pass even when a.cmp(b) becomes b.cmp(a) in sorted()
    ┌─ src/library.rs:17
    │
 16 │ pub fn sorted(mut names: Vec<String>) -> Vec<String> {
 17 │     names.sort_by(|a, b| a.cmp(b));
    │                            ^^^ changed to b.cmp(a)
 18 │     names
    │
    = mutant  - names.sort_by(|a, b| a.cmp(b));
              + names.sort_by(|a, b| b.cmp(a));
    = operator  library/reverse-ordering · https://docs.mutastic.io/rust/operators/library/#reverse-ordering
    = note: covered by library::tests::sorting_keeps_every_name (its 1 covering test still passes)
    = help: use inputs where a.cmp(b) and b.cmp(a) differ, and assert what sorted() does

    done when  mutastic verify m6a7d7d94 fixtures/operators passes
    reproduce  mutastic run --only=m6a7d7d94 fixtures/operators
    or ignore  mutastic ignore m6a7d7d94 --reason="<why>" fixtures/operators
```

**The test that catches it:** one with input out of order, asserting the order that comes out.

<!-- added to: fixtures/operators/src/library.rs -->
```rust
#[test]
fn names_come_out_in_order() {
    let names = vec!["cy".to_string(), "al".to_string(), "bo".to_string()];
    assert_eq!(sorted(names), vec!["al", "bo", "cy"]);
}
```

**Edition notes:** the Java edition has this operator too, `library/reverse-ordering`, which swaps
`compareTo`'s operands, and leaves out a comparator's or a list's `reversed()` and
`Collections.reverseOrder(c)`.

## Swap ends

`library/swap-ends`, in the `stronger` set. One end of a collection becomes the other: `first` and
`last`, `front` and `back` (and their `_mut` forms), and a `BTreeMap`'s and a `BTreeSet`'s
`first_key_value` and `last_key_value`, `first_entry` and `last_entry`, and `pop_first` and
`pop_last`. It goes unnoticed when no test has a collection whose ends differ.

**The bug it stands for:** the wrong end: the oldest entry where the newest was meant, the head of a
queue for its tail. With one element both ends are the same, and one element is what tests often
have.

<!-- from: fixtures/operators/src/library.rs -->
```rust
/// The latest reading: the last one taken.
pub fn latest(readings: &[i32]) -> Option<i32> {
    readings.last().copied()
}
```

<!-- from: fixtures/operators/src/library.rs -->
```rust
#[test]
fn one_reading() {
    assert_eq!(latest(&[20]), Some(20));
}
```

With one reading, it's both the first and the last:

<!-- output: operators/library/swap-ends -->
```text
  ✗ MISSED  tests pass even when last becomes first in latest()
    ┌─ src/library.rs:27
    │
 26 │ pub fn latest(readings: &[i32]) -> Option<i32> {
 27 │     readings.last().copied()
    │              ^^^^ last changed to first
 28 │ }
    │
    = mutant  - readings.last().copied()
              + readings.first().copied()
    = operator  library/swap-ends · https://docs.mutastic.io/rust/operators/library/#swap-ends
    = note: covered by library::tests::one_reading (its 1 covering test still passes)
    = help: use inputs where last and first give different results, and assert what latest() does

    done when  mutastic verify m0052d2da fixtures/operators passes
    reproduce  mutastic run --only=m0052d2da fixtures/operators
    or ignore  mutastic ignore m0052d2da --reason="<why>" fixtures/operators
```

**The test that catches it:** one with a collection whose ends differ, asserting which end comes
back.

<!-- added to: fixtures/operators/src/library.rs -->
```rust
#[test]
fn the_last_reading_is_the_latest() {
    assert_eq!(latest(&[20, 23]), Some(23));
}
```

**Edition notes:** an iterator's `last` is left alone, as an iterator has no `first`. The Java
edition has this operator too, `library/swap-ends`, for `getFirst` and `getLast`, a `Deque`'s and a
`SortedSet`'s first and last, and a `SortedMap`'s first and last key and entry.

## String constant

`mutastic/string-constant`, in the `stronger` set. A string in the code becomes `""`, and `""`
becomes `"mutastic"`. Not a returned one, which is return value's, and not one inside a macro such
as `format!`, whose tokens mutastic leaves alone. A string given to `Err`, `context`,
`with_context` or `wrap_err`, straight or through `.into()`, `.to_string()` or `String::from`, is a
message for people: it's made and skipped as arid, `arid: only an error's message`, and one given
to `expect` as `arid: only a failed check's message`.

**The bug it stands for:** the wrong key, name or format: a typo in a header, a separator someone
changed in one place and not the other. The compiler can't check any of it.

<!-- from: fixtures/operators/src/library.rs -->
```rust
pub fn header(columns: &[&str]) -> String {
    columns.join(", ")
}
```

<!-- from: fixtures/operators/src/library.rs -->
```rust
#[test]
fn one_column() {
    assert_eq!(header(&["name"]), "name");
}
```

With one column there's nothing to separate:

<!-- output: operators/library/string-constant -->
```text
  ✗ MISSED  tests pass even when ", " becomes "" in header()
    ┌─ src/library.rs:22
    │
 21 │ pub fn header(columns: &[&str]) -> String {
 22 │     columns.join(", ")
    │                  ^^^^ changed to ""
 23 │ }
    │
    = mutant  - columns.join(", ")
              + columns.join("")
    = operator  mutastic/string-constant · https://docs.mutastic.io/rust/operators/library/#string-constant
    = note: covered by library::tests::one_column (its 1 covering test still passes)
    = help: use inputs where ", " and "" differ, and assert what header() does

    done when  mutastic verify m55b8a89c fixtures/operators passes
    reproduce  mutastic run --only=m55b8a89c fixtures/operators
    or ignore  mutastic ignore m55b8a89c --reason="<why>" fixtures/operators
```

**The test that catches it:** one whose result depends on the text.

<!-- added to: fixtures/operators/src/library.rs -->
```rust
#[test]
fn columns_are_separated_by_commas() {
    assert_eq!(header(&["name", "email"]), "name, email");
}
```

**Edition notes:** the Java edition has this operator too, `mutastic/string-constant`, and skips as
arid what goes into a log or an exception's message, as this edition skips an error's.

## Regex constant

`mutastic/regex-constant`, in the `extended` set. The pattern given to `Regex::new` becomes ones
that differ and still compile: an anchor dropped, a class turned round. It goes unnoticed when no
test gives the regular expression text it should reject.

**The bug it stands for:** an expression that accepts more than it should, or less: a missing
anchor, a class the wrong way round. Tests of a regular expression tend to try text that should
match, and an unanchored `\d+` finds `abc123` too.

The fixtures depend on no crates, so there's no card here from the `regex` crate itself. The truth
fixture has a stand-in `Regex` that mutastic knows by its path, and `mutastic mutants` shows what
it makes:

<!-- from: fixtures/truth/src/lib.rs -->
```rust
let re = Regex::new(r"^\d+$").unwrap();
```

<!-- output: operators/library/regex-constant -->
```text
md8834f6e src/lib.rs:535:25 mutastic/regex-constant r"^\d+$" becomes r"\d+$" in patterns
mf7d51f60 src/lib.rs:535:25 mutastic/regex-constant r"^\d+$" becomes r"^\d+" in patterns
mf617b484 src/lib.rs:535:25 mutastic/regex-constant r"^\d+$" becomes r"^\D+$" in patterns
no estimate: no run is recorded here yet; run once to get estimates, or add --estimate
3 mutants
```

**The test that catches it:** text that only one of the two matches, at each end: `abc123` and
`123abc` as well as `123`.

**Edition notes:** the Java edition has this operator too, `mutastic/regex-constant`, for
`Pattern.compile`, `matches`, `split` and the `replace` methods.

## Remove step

`bigdecimal/remove-step`, in the `extended` set: the Java edition's `BigDecimal` operator, for
`rust_decimal`. A rounding or scaling step is left out: `x.round_dp(2)`, `round_sf`, `normalize()`
and `trunc_with_scale` become `x`. It goes unnoticed when no test uses a value the step would change.

**The bug it stands for:** a rounding step left out, so an amount keeps more decimal places than it
should, and a total adds up from values nobody rounded.

As with regular expressions, the truth fixture has a stand-in `Decimal`, known by its method's
name:

<!-- from: fixtures/truth/src/lib.rs -->
```rust
let price = Decimal(x as i64 * 137).round_dp(1);
```

<!-- output: operators/library/remove-step -->
```text
ma0a93565 src/lib.rs:536:41 bigdecimal/remove-step .round_dp(1) is left out in patterns
no estimate: no run is recorded here yet; run once to get estimates, or add --estimate
1 mutant
```

**The test that catches it:** an amount with more places than the step keeps, asserting what comes
out.

**Edition notes:** the Java edition has this operator too, `bigdecimal/remove-step`, in its
`BigDecimal` plugin, for `BigDecimal`'s `setScale`, `round`, `stripTrailingZeros`, `abs` and
`negate`.
