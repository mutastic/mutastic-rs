//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn a_key_waiting_is_read() {
    assert_eq!(key_from(&Fake(Some(u16::from(b't')))), Some(b't'));
}

#[test]
fn no_key_waiting_is_none_and_isnt_read() {
    assert_eq!(key_from(&Fake(None)), None);
}

#[test]
fn a_key_past_a_byte_is_none() {
    assert_eq!(key_from(&Fake(Some(0x0442))), None);
}
