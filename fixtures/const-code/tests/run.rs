use const_code::{first_slot, fits, next_id, slots, three, Size, BOX, LIMIT};

#[test]
fn an_order_up_to_the_limit_fits() {
    assert!(fits(5));
    assert!(!fits(6));
}

#[test]
fn const_values() {
    assert_eq!(LIMIT, 5);
    assert_eq!(BOX, 10);
    assert_eq!(next_id(1), 2);
    assert_eq!(slots().len(), 4);
    assert_eq!(first_slot(), 0);
    assert_eq!(three().slots.len(), 3);
    assert_eq!(Size::Large as u8, 2);
    assert_eq!(Size::Small as u8, 1);
}
