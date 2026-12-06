use shed_catalog::Catalog;

use crate::keys;

#[test]
fn each_acp_record_names_its_execute_keys_and_an_empty_name_is_refused() {
    let catalog = Catalog::built_in();
    let execute = |id: &str| catalog.by_id(id).and_then(|p| p.execute.clone());
    assert_eq!(
        execute("antigravity-acp"),
        Some(keys(&["CommandLine"], &["Cwd"]))
    );
    let common = keys(&["command", "cmd", "script"], &["cwd", "workdir"]);
    for id in ["claude-acp", "codex-acp", "gemini", "opencode", "pi-acp"] {
        assert_eq!(execute(id), Some(common.clone()), "{id}");
    }
    assert_eq!(execute("deepseek"), None);
    let row = "[execute]\ncommand_keys = [\"\"]\ncwd_keys = [\"cwd\"]";
    let refused = catalog.over("codex", row).err().unwrap_or_default();
    assert!(
        refused.starts_with("codex: codex-acp: [execute]"),
        "{refused}"
    );
}
