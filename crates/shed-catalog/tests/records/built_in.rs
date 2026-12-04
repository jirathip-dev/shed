use shed_catalog::Catalog;

#[test]
fn each_built_in_record_is_one_file_under_its_id_and_gemini_has_one_id() {
    let catalog = Catalog::built_in();
    let ids: Vec<_> = catalog
        .iter()
        .map(|e| (e.provider.id.as_str(), e.source.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            ("antigravity-acp", "built-in"),
            ("claude-acp", "built-in"),
            ("codex-acp", "built-in"),
            ("copilot-365", "built-in"),
            ("deepseek", "built-in"),
            ("gemini", "built-in"),
            ("opencode", "built-in"),
            ("pi-acp", "built-in")
        ]
    );
    let gemini = catalog.by_agent("gemini").cloned().unwrap_or_default();
    assert_eq!(gemini.id, "gemini");
    assert!(catalog.by_id("gemini-acp").is_none());
    let agy = catalog
        .by_agent("antigravity-acp")
        .cloned()
        .unwrap_or_default();
    assert_eq!(agy.id, "antigravity-acp");
}
