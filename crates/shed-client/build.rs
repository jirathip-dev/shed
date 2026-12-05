#[path = "../../build/collect.rs"]
mod collect;

use std::{fs, io};

fn main() -> io::Result<()> {
    let mut text = String::from("calls! {\n");
    for row in collect::rows("src/calls", "rs")? {
        text.push_str(&fs::read_to_string(&row.path)?);
        text.push('\n');
    }
    text.push_str("}\n");
    collect::write("calls.rs", &text)
}
