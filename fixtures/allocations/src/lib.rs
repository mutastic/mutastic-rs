//! A hot path whose tests hold it to allocating nothing, with a counting allocator, as a
//! zero-allocation test does: the coverage pass records the calls they make, and that recording
//! mustn't allocate in the code under test, or such a test fails only under mutastic.

/// The day of the week of a day counted from 1 January 1970, a Thursday: 0 for Monday.
pub fn day_of_week(epoch_day: i64) -> i64 {
    (epoch_day + 3).rem_euclid(7)
}

/// Whether a day counted from 1 January 1970 is a Saturday or a Sunday.
pub fn weekend(epoch_day: i64) -> bool {
    day_of_week(epoch_day) >= 5
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::hint::black_box;

    std::thread_local! {
        static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    }

    /// The system's allocator, counting the allocations each thread makes.
    struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
            System.alloc(layout)
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            System.dealloc(pointer, layout)
        }
    }

    #[global_allocator]
    static COUNTING: Counting = Counting;

    /// How many allocations `work` makes on this thread.
    fn allocations_in(work: impl FnOnce()) -> usize {
        let before = ALLOCATIONS.with(Cell::get);
        work();
        ALLOCATIONS.with(Cell::get) - before
    }

    #[test]
    fn a_cold_call_allocates_nothing() {
        let mut day = 0;
        assert_eq!(allocations_in(|| day = day_of_week(black_box(20_440))), 0);
        assert_eq!(day, 3);
    }

    #[test]
    fn calls_with_new_values_allocate_nothing() {
        let mut weekends = 0;
        let count = allocations_in(|| {
            for epoch_day in 0..10_000 {
                weekends += usize::from(weekend(black_box(epoch_day)));
            }
        });
        assert_eq!(count, 0);
        assert_eq!(weekends, 2_858);
        assert!(weekend(2) && weekend(3) && !weekend(4) && !weekend(1));
    }
}
