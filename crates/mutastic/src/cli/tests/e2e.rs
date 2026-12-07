//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn each_choice_declared_is_taken_and_no_other() {
    for option in commands::OPTIONS.iter().filter(|o| !o.choices.is_empty()) {
        let command = commands::command(option.commands[0]).unwrap();
        let line = |value: &str| {
            let mut line = option.example_for::<crate::rust_edition::Rust>(command);
            let given = line
                .split(' ')
                .find(|word| word.starts_with(&format!("--{}=", option.name)))
                .unwrap()
                .to_string();
            line = line.replace(&given, &format!("--{}={value}", option.name));
            words(&line)
        };
        for choice in option.choices {
            assert_eq!(check(&line(choice)), Ok(()), "--{}={choice}", option.name);
        }
        assert!(check(&line("nonsense")).is_err(), "--{}", option.name);
    }
}
