use std::path::Path;

use crate::collect;

/// The handlers' `mod` lines and the `match` from `Method` to each.
pub fn methods(home: &Path) -> Result<String, String> {
    let rows = collect::rows(home, "src/methods", "rs")?;
    let mods: String = rows.iter().map(collect::Row::module).collect();
    let mut arms = Vec::new();
    for row in &rows {
        let text = &row.text;
        let wait = if text.contains("async fn call(") {
            ".await"
        } else {
            ""
        };
        let (variant, stem) = (row.variant(), &row.stem);
        let call = format!("{stem}::call(cx){wait}");
        let call = if text.contains("-> Value {") {
            format!("Ok({call})")
        } else {
            call
        };
        arms.push(format!("Method::{variant} => {call},\n"));
    }
    let arms = arms.concat();
    Ok(format!(
        "use crate::call::{{Call, Reply}};\nuse crate::proto::Method;\n{mods}\n\
         pub(super) async fn call(cx: &mut Call<'_>) -> Reply {{\nmatch cx.method {{\n{arms}}}\n}}\n"
    ))
}

/// `Command`, one variant a file of `src/cmd/`, and its matches.
pub fn commands(home: &Path) -> Result<String, String> {
    let rows = collect::rows(home, "src/cmd", "rs")?;
    let mods: String = rows.iter().map(collect::Row::module).collect();
    let (mut variants, mut on, mut run) = (Vec::new(), Vec::new(), Vec::new());
    for row in &rows {
        let (variant, stem) = (row.variant(), &row.stem);
        let text = &row.text;
        if text.contains("pub enum Args") {
            variants.push("#[command(subcommand)]\n".to_owned());
        }
        variants.push(format!("{variant}(Box<{stem}::Args>),\n"));
        if text.contains("pub fn on(") {
            on.push(format!("Command::{variant}(a) => {stem}::on(a),\n"));
        } else {
            on.push(format!("Command::{variant}(_) => {stem}::ON,\n"));
        }
        run.push(format!("Command::{variant}(a) => {stem}::run(cx, *a),\n"));
    }
    let (variants, on, run) = (variants.concat(), on.concat(), run.concat());
    Ok(format!(
        "{mods}\n#[derive(clap::Subcommand)]\npub enum Command {{\n{variants}}}\n\n\
         pub fn on(command: &Command) -> crate::cx::On {{\nmatch command {{\n{on}}}\n}}\n\n\
         pub fn run(cx: &crate::cx::Cx<'_>, command: Command) -> anyhow::Result<()> {{\n\
         match command {{\n{run}}}\n}}\n"
    ))
}

/// `Action`, one variant a file of `src/cmd/account/`, and its match.
pub fn actions(home: &Path) -> Result<String, String> {
    let rows = collect::rows(home, "src/cmd/account", "rs")?;
    let mods: String = rows.iter().map(collect::Row::module).collect();
    let (mut variants, mut run) = (Vec::new(), Vec::new());
    for row in &rows {
        let (variant, stem) = (row.variant(), &row.stem);
        variants.push(format!("{variant}({stem}::Args),\n"));
        run.push(format!("Action::{variant}(a) => {stem}::run(cx, a),\n"));
    }
    let (variants, run) = (variants.concat(), run.concat());
    Ok(format!(
        "{mods}\n#[derive(clap::Subcommand)]\nenum Action {{\n{variants}}}\n\n\
         fn act(cx: &crate::cx::Cx<'_>, action: Action) -> anyhow::Result<()> {{\n\
         match action {{\n{run}}}\n}}\n"
    ))
}

/// The doctor's rows, in file-name order.
pub fn doctor(home: &Path) -> Result<String, String> {
    let rows = collect::rows(home, "src/doctor", "rs")?;
    let mut mods = Vec::new();
    let mut list = Vec::new();
    for row in &rows {
        let name = row.stem.trim_start_matches(|c: char| c.is_ascii_digit());
        let name = name.trim_start_matches('_');
        mods.push(collect::module(name, &row.file));
        list.push(format!("{name}::rows"));
    }
    let (mods, list) = (mods.concat(), list.join(", "));
    Ok(format!(
        "{mods}\nconst ROWS: &[fn(&Checks<'_>) -> Vec<Row>] = &[{list}];\n"
    ))
}

/// The agents' wires.
pub fn wires(home: &Path) -> Result<String, String> {
    let rows = collect::rows(home, "src/providers", "rs")?;
    let mods: String = rows.iter().map(collect::Row::module).collect();
    let wires: Vec<String> = rows
        .iter()
        .map(|r| format!("({:?}, {}::wire),\n", r.stem, r.stem))
        .collect();
    let wires = wires.concat();
    Ok(format!(
        "{mods}\nconst WIRES: &[(&str, MakeWire)] = &[\n{wires}];\n"
    ))
}

/// The typed calls, in one macro call.
pub fn calls(home: &Path) -> Result<String, String> {
    let rows = collect::rows(home, "src/calls", "rs")?;
    let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
    Ok(format!("calls! {{\n{}}}\n", texts.join("\n")))
}

/// The built-in agent records, each a folder of TOML parts.
pub fn providers(home: &Path) -> Result<String, String> {
    let mut records = Vec::new();
    for agent in collect::names(&home.join("providers"))? {
        let dir = format!("providers/{agent}");
        if !home.join(&dir).is_dir() {
            continue;
        }
        let parts: Vec<String> = collect::rows(home, &dir, "toml")?
            .iter()
            .map(|p| format!("({:?}, include_str!(\"../{}\")),\n", p.stem, p.file))
            .collect();
        records.push(format!("({agent:?}, &[\n{}]),\n", parts.concat()));
    }
    Ok(format!("&[\n{}]\n", records.concat()))
}
