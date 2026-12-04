use shed_catalog::Catalog;

#[test]
fn a_probe_that_starts_its_agent_in_print_mode_loads_no_settings_hooks_mcp_or_session() {
    let passive = [
        r#"--setting-sources """#,
        r#"--settings '{"disableAllHooks":true}'"#,
        "--strict-mcp-config",
        "--no-session-persistence",
    ];
    let catalog = Catalog::built_in();
    let mut sessions = Vec::new();
    for p in catalog.iter().map(|e| &e.provider) {
        let usage = p.usage.as_ref().map(|u| u.command.as_str());
        for probe in [p.status.as_deref(), usage].into_iter().flatten() {
            if probe.contains(&format!("{} -p", p.agent)) {
                let missing: Vec<_> = passive.iter().filter(|f| !probe.contains(**f)).collect();
                assert!(missing.is_empty(), "{}'s probe lacks {missing:?}", p.id);
                sessions.push(p.id.as_str());
            }
        }
    }
    assert_eq!(sessions, ["claude-acp"]);
}
