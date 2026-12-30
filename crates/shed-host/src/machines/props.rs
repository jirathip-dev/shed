use std::fs;
use std::path::PathBuf;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::{Machine, check, load, put, take};
use crate::temp::temp_dir;

const NAMES: [&str; 4] = ["box", "box-2", "script", "b_"];
const LETTERS: &[char] = &[
    'a', 'Z', '0', '@', '.', ':', '-', '_', '#', '=', '[', ']', '{', '}', ',', '\'', '"', '\\',
    ' ', '\t', '\n', '\u{85}', '\u{a0}', '\u{2028}', 'é', '世', '%', '$',
];
const OTHERS: &str = "[script]\nmax = 3\n\n[models]\nfast = \"x\"\n";

fn word(most: usize) -> impl Strategy<Value = String> {
    let letter = prop_oneof![3 => select(&['a', '0', '@', '.'][..]), 1 => select(LETTERS)];
    vec(letter, 0..most).prop_map(String::from_iter)
}

#[derive(Debug, Clone)]
enum Op {
    Put(String, String, Option<PathBuf>),
    Take(String),
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let name = || prop_oneof![4 => select(&NAMES[..]).prop_map(str::to_owned), 1 => word(4)];
    let config = word(6).prop_map(|w| PathBuf::from(format!("/{w}")));
    vec(
        prop_oneof![
            3 => (name(), word(9), proptest::option::of(config)).prop_map(|(n, t, c)| Op::Put(n, t, c)),
            1 => name().prop_map(Op::Take),
        ],
        1..9,
    )
}

proptest! {
    #[test]
    fn prop_the_machines_file_reads_back_what_was_accepted_and_keeps_every_other_table(
        ops in ops(),
        others in any::<bool>(),
    ) {
        let path = temp_dir("machines-props").join("config.toml");
        if others {
            fs::write(&path, OTHERS).expect("write");
        }
        let mut held: Vec<Machine> = Vec::new();
        for op in ops {
            match op {
                Op::Put(name, target, config) => {
                    let Ok(machine) = check(&name, &target, config) else {
                        continue;
                    };
                    prop_assert!(!machine.target.starts_with('-'), "ssh reads an option");
                    put(&path, &machine).expect("put");
                    match held.iter_mut().find(|m| m.name == name) {
                        Some(old) => *old = machine,
                        None => held.push(machine),
                    }
                }
                Op::Take(name) => {
                    take(&path, &name).expect("take");
                    held.retain(|m| m.name != name);
                }
            }
            prop_assert_eq!(&load(&path).expect("load"), &held);
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        prop_assert!(!others || text.ends_with(OTHERS), "{}", text);
    }
}
