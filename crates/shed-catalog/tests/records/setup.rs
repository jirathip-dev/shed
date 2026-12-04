use crate::record;

#[test]
fn claudes_setup_files_hold_its_settings() {
    let c = record("claude");
    assert!(c.setup_files.iter().any(|f| f == "settings.json"));
}
