//! Starts from whatever the outbox holds, as the Java edition's `left-files` sample does. A mutant
//! that keeps a sent message leaves it there, so from then on this test fails with or without a
//! mutant, until the file goes.

#[test]
fn a_sent_message_is_not_left_unsent() {
    assert_eq!(outbox::send("hello").unwrap(), "sent hello");
    assert_eq!(outbox::unsent().unwrap(), Vec::<String>::new());
}
