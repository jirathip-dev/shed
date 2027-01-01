#[path = "../src/providers/claude.rs"]
mod claude;
#[path = "../src/providers/plain.rs"]
mod plain;

const WIRES: &[(&str, MakeWire)] = &[
    ("claude", claude::wire),
    ("plain", plain::wire),
];
