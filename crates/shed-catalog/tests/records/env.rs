use crate::record;

#[test]
fn antigravity_runs_with_file_storage_forced() {
    let agy = record("antigravity-acp");
    assert_eq!(
        agy.env
            .get("AGY_ACP_FORCE_FILE_STORAGE")
            .map(String::as_str),
        Some("1")
    );
}
