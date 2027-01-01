#![forbid(unsafe_code)]

/// A folder read as a table: one file a row, in file-name order.
pub mod collect;
/// The flow tables: `flows/<flow>.md` checked, then written as a module and as a chart.
pub mod flows;
/// The module lists and matches of the folders that hold one file a command, handler, check or agent.
pub mod lists;
/// The protocol's enums and structs, from the rows of the `shed-proto` crates.
pub mod protocol;
mod source;
/// The codec table of each item marked `#[cfg_attr(false, record)]`, from its own `serde(...)` attributes.
pub mod tables;

use std::fs;
use std::io;
use std::path::Path;

use crate::source::Source;

/// Every generated file of the workspace at `root`: its path from there, and its text.
pub fn files(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut add = |name: &str, file: &str, text: String| {
        out.push((format!("crates/{name}/generated/{file}"), text));
    };
    let home = |name: &str| root.join("crates").join(name);
    for (file, text) in protocol::method_files(&home("shed-proto"))? {
        add("shed-proto", file, tidy(&text));
    }
    let flow = home("shed-proto-flow");
    add(
        "shed-proto-flow",
        "errors.rs",
        tidy(&protocol::errors(&flow)?),
    );
    let flows = flows::load(&flow.join("flows"))?;
    let modules: Vec<String> = flows.iter().map(flows::module).collect::<Result<_, _>>()?;
    add("shed-proto-flow", "flows.rs", tidy(&modules.concat()));
    let provider = protocol::provider(&home("shed-proto-agents"))?;
    add("shed-proto-agents", "provider.rs", tidy(&provider));
    let events = protocol::events(&home("shed-proto-events"))?;
    add("shed-proto-events", "event_kinds.rs", events);
    let methods = lists::methods(&home("shed-server"))?;
    add("shed-server", "methods.rs", tidy(&methods));
    let commands = home("shed-commands");
    add(
        "shed-commands",
        "cmd.rs",
        tidy(&lists::commands(&commands)?),
    );
    add(
        "shed-commands",
        "account.rs",
        tidy(&lists::actions(&commands)?),
    );
    add(
        "shed-commands",
        "doctor.rs",
        tidy(&lists::doctor(&commands)?),
    );
    add(
        "shed-lane",
        "wires.rs",
        tidy(&lists::wires(&home("shed-lane"))?),
    );
    add(
        "shed-client",
        "calls.rs",
        lists::calls(&home("shed-client"))?,
    );
    let providers = lists::providers(&home("shed-catalog"))?;
    add("shed-catalog", "providers.rs", tidy(&providers));
    for name in collect::names(&root.join("crates"))? {
        if name.starts_with("shed-proto") {
            for row in collect::rows(&home(&name), "src", "rs")? {
                let tables =
                    tables::nulls_are_said(&row.text).and_then(|()| tables::tables(&row.text));
                let tables = tables.map_err(|e| format!("{name}/{}: {e}", row.file))?;
                if !tables.is_empty() {
                    add(&name, &format!("tables/{}.rs", row.stem), tidy(&tables));
                }
            }
        }
    }
    let twins = home("shed-record").join("tests/units/by_serde.rs");
    let twins = fs::read_to_string(&twins).map_err(|e| format!("{}: {e}", twins.display()))?;
    let by_serde =
        |l: &&str| l.trim_start().starts_with("#[serde(") || l.starts_with("use serde::");
    let plain = twins.lines().filter(|l| !by_serde(l));
    let plain: Vec<String> = plain
        .map(|l| l.replace(", Serialize, Deserialize", "") + "\n")
        .collect();
    let twins = plain.concat() + &tidy(&tables::tables(&twins)?);
    add("shed-record", "by_record.rs", twins);
    for row in collect::rows(&home("shed-record"), "tests/rows", "rs")? {
        let text = tables::left_out(&row.text)? + "\n" + &tidy(&tables::tables(&row.text)?);
        add("shed-record", &format!("rows/{}.rs", row.stem), text);
    }
    Ok(out)
}

/// Writes `files` in the workspace at `root` and removes its strays; refused before it touches a file where `strays` is.
pub fn write(root: &Path, files: &[(String, String)]) -> Result<(), String> {
    let failed = |file: &str, e: io::Error| format!("{file}: {e}");
    for file in strays(root, files)? {
        fs::remove_file(root.join(&file)).map_err(|e| failed(&file, e))?;
    }
    for (file, text) in files {
        let path = root.join(file);
        if fs::read_to_string(&path).is_ok_and(|have| have == *text) {
            continue;
        }
        let dir = path.parent().unwrap_or(root);
        let written = fs::create_dir_all(dir).and_then(|()| fs::write(&path, text));
        written.map_err(|e| failed(file, e))?;
    }
    Ok(())
}

/// The files at any depth under a `generated/` folder of the workspace at `root` that `files` does not name; refused while the path to such a folder, or to one of `files`, goes through a symlink.
pub fn strays(root: &Path, files: &[(String, String)]) -> Result<Vec<String>, String> {
    for (file, _) in files {
        unlinked(root, file)?;
    }
    let mut found = Vec::new();
    for name in collect::names(&root.join("crates"))? {
        let dir = format!("crates/{name}/generated");
        if root.join(&dir).is_dir() {
            unlinked(root, &dir)?;
            within(root, &dir, &mut found)?;
        }
    }
    found.retain(|f| !files.iter().any(|(file, _)| file == f));
    Ok(found)
}

fn unlinked(root: &Path, file: &str) -> Result<(), String> {
    let mut path = root.to_path_buf();
    for part in Path::new(file) {
        path.push(part);
        if path.is_symlink() {
            return Err(format!(
                "{file}: {} is a symlink: what it names is not the generator's to write or remove",
                path.display()
            ));
        }
    }
    Ok(())
}

fn within(root: &Path, dir: &str, found: &mut Vec<String>) -> Result<(), String> {
    for name in collect::names(&root.join(dir))? {
        let inner = format!("{dir}/{name}");
        let path = root.join(&inner);
        if path.is_dir() && !path.is_symlink() {
            within(root, &inner, found)?;
        } else {
            found.push(inner);
        }
    }
    Ok(())
}

fn tidy(text: &str) -> String {
    let source = Source::new(text.trim_start());
    let mut rest = text.trim_start();
    let mut depth = 0_usize;
    let mut out = String::new();
    for bare in source.whole().bare.split_terminator('\n') {
        let (line, after) = rest.split_at(bare.len());
        rest = after.strip_prefix('\n').unwrap_or(after);
        let line = line.trim();
        let steps = bare.chars().map(|c| match c {
            '(' | '[' | '{' => 1,
            ')' | ']' | '}' => -1,
            _ => 0,
        });
        let open: i32 = steps.sum();
        let closes = line.starts_with([')', ']', '}']);
        if closes {
            depth = depth.saturating_sub(1);
        }
        let more = usize::from(line.starts_with("+ "));
        if !line.is_empty() {
            out.push_str(&"    ".repeat(depth + more));
            out.push_str(line);
        }
        out.push('\n');
        if open > 0 || (closes && open == 0) {
            depth += 1;
        }
    }
    out
}
