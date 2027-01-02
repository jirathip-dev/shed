#[test]
fn is_killed() {
    std::process::Command::new("sh").args(["-c", "kill -KILL $PPID"]).status().unwrap();
}
