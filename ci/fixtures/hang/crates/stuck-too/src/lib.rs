#[test]
fn never_ends_too() {
    let mut child = std::process::Command::new("sleep").arg("1020").spawn().unwrap();
    let pids = format!("{}\n{}\n", std::process::id(), child.id());
    std::fs::write(std::env::temp_dir().join("hang-group"), pids).unwrap();
    child.wait().unwrap();
}
