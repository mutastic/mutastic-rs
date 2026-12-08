//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn t_asks_whats_running_and_other_keys_dont() {
    static ASKED_HERE: AtomicBool = AtomicBool::new(false);
    let log = Arc::new(Mutex::new(Vec::new()));
    let held = Held(Arc::clone(&log));
    let listener = Listener::start(true, || Some(held), typed(b"xq", &log), &ASKED_HERE);
    assert!(listener.reader.is_some());
    while log.lock().unwrap().len() < 4 {
        std::thread::yield_now();
    }
    assert!(!ASKED_HERE.load(Ordering::Relaxed));
    drop(listener);

    let log = Arc::new(Mutex::new(Vec::new()));
    let held = Held(Arc::clone(&log));
    let listener = Listener::start(true, || Some(held), typed(b"xt", &log), &ASKED_HERE);
    while !ASKED_HERE.load(Ordering::Relaxed) {
        std::thread::yield_now();
    }
    drop(listener);
}

#[test]
fn the_reader_stops_before_the_terminal_goes_back_to_lines() {
    static ASKED_HERE: AtomicBool = AtomicBool::new(false);
    let log = Arc::new(Mutex::new(Vec::new()));
    let held = Held(Arc::clone(&log));
    let listener = Listener::start(true, || Some(held), typed(b"", &log), &ASKED_HERE);
    while log.lock().unwrap().is_empty() {
        std::thread::yield_now();
    }
    drop(listener);
    let log = log.lock().unwrap();
    assert_eq!(log.last(), Some(&"let go"), "{log:?}");
    assert_eq!(log.iter().filter(|&&event| event == "let go").count(), 1);
}

#[test]
fn off_a_terminal_nothing_is_taken_or_read() {
    static ASKED_HERE: AtomicBool = AtomicBool::new(false);
    let log = Arc::new(Mutex::new(Vec::new()));
    let listener: Listener<Held> = Listener::start(
        false,
        || panic!("the terminal was taken"),
        typed(b"t", &log),
        &ASKED_HERE,
    );
    assert!(listener.reader.is_none());
    drop(listener);
    assert!(log.lock().unwrap().is_empty());
}

#[test]
fn a_terminal_that_cant_be_taken_isnt_read() {
    static ASKED_HERE: AtomicBool = AtomicBool::new(false);
    let log = Arc::new(Mutex::new(Vec::new()));
    let listener: Listener<Held> = Listener::start(true, || None, typed(b"t", &log), &ASKED_HERE);
    assert!(listener.reader.is_none());
    drop(listener);
    assert!(log.lock().unwrap().is_empty());
    assert!(!ASKED_HERE.load(Ordering::Relaxed));
}
