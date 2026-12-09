//! Const code, worked out as the crate compiles, beside code that runs in the tests.

/// The most items an order may hold.
pub const LIMIT: u32 = 2 + 3;

/// The items a full box holds.
pub static BOX: u32 = LIMIT * 2;

/// The id after `id`.
pub const fn next_id(id: u32) -> u32 {
    id + 1
}

/// A batch of `N` slots, two unless said.
pub struct Batch<const N: usize = { 1 + 1 }> {
    pub slots: [u8; N],
}

/// How big a box is, by how many it holds.
pub enum Size {
    Small = 1,
    Large = 1 + 1,
}

/// Whether an order of `items` fits.
pub fn fits(items: u32) -> bool {
    items <= LIMIT
}

/// Four empty slots.
pub fn slots() -> [u8; 4] {
    [0; 2 + 2]
}

/// The first slot's place, worked out in a const block.
pub fn first_slot() -> usize {
    const { 3 - 3 }
}

/// A batch of three.
pub fn three() -> Batch<{ 1 + 2 }> {
    Batch { slots: [0; 3] }
}
