#[path = "../shed-proto/build/collect.rs"]
mod collect;

use std::fs;

fn main() -> std::io::Result<()> {
    let dir = fs::canonicalize("providers")?;
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut agents: Vec<_> = fs::read_dir(&dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    agents.retain(|p| p.is_dir());
    agents.sort();
    let mut records = Vec::new();
    for agent in agents {
        let parts: Vec<String> = collect::rows(&agent.display().to_string(), "toml")?
            .iter()
            .map(|r| format!("({:?}, include_str!({:?})), ", r.stem, r.path))
            .collect();
        let name = agent.file_name().unwrap_or_default().to_string_lossy();
        records.push(format!("({name:?}, &[{}]), ", parts.concat()));
    }
    collect::write("providers.rs", &format!("&[{}]\n", records.concat()))
}
