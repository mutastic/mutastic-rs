//! What an order ships for: free from 50, and 5 below it.

pub fn shipping(total: u32) -> u32 {
    if total >= 50 {
        0
    } else {
        5
    }
}
