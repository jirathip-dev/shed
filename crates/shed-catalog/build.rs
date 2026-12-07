use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn sorted(dir: &Path, keep: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    paths.retain(|p| keep(p));
    paths.sort();
    Ok(paths)
}

fn main() -> io::Result<()> {
    let mut records = Vec::new();
    for agent in sorted(&fs::canonicalize("providers")?, Path::is_dir)? {
        let parts: Vec<String> = sorted(&agent, |p| p.extension().is_some_and(|e| e == "toml"))?
            .iter()
            .map(|p| {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy();
                format!("({stem:?}, include_str!({:?})), ", p.display().to_string())
            })
            .collect();
        let name = agent.file_name().unwrap_or_default().to_string_lossy();
        records.push(format!("({name:?}, &[{}]), ", parts.concat()));
    }
    let out = env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("OUT_DIR is unset"))?;
    fs::write(
        Path::new(&out).join("providers.rs"),
        format!("&[{}]\n", records.concat()),
    )
}
