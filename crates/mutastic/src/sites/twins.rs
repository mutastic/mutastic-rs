//! Mutants at one place that always do the same: twins. Their ids were kept before mutastic knew
//! they're alike, and an id once kept names its mutant for good, so each is still made; but only
//! one of them runs, and each other is skipped as `twin: same as <id>`, naming it, so the place
//! counts once in the score. The core marks them ([`mutastic_core::twins`]), as it does for every
//! edition; this says what the Rust edition's sets are.
//!
//! Two ways are known. The same code: two operators that replace the same code with the same
//! code, as mutastic/return-value and mutastic/remove-conditional both make a returned `n > 0`
//! `true`. And a comparison of a value the source proves unsigned with 0, which only ever sees 0
//! and above: two changes that give the same for both are twins, `n > 0` made `n >= 0` and made
//! `true`.

use super::{Mutant, DEFAULTS, STRONGER};

pub use mutastic_core::twins::{code_key, partner_of, SAME_AS};

/// Skips each mutant that is the same as one found before it, as the same as the one that runs:
/// the first in the defaults, then stronger, then extended.
pub(super) fn mark(mutants: &mut [Mutant]) {
    mutastic_core::twins::mark(mutants, DEFAULTS, STRONGER);
}
