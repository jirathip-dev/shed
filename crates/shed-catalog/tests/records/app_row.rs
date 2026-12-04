use shed_catalog::Catalog;
use shed_proto::AgentInfo;

use crate::host;

#[test]
fn an_apps_row_sets_its_keys_over_the_served_record_and_an_unknown_key_names_the_row() {
    let served: Vec<AgentInfo> = (Catalog::load(&host()).0.iter())
        .map(|e| AgentInfo {
            id: e.provider.id.clone(),
            source: Some(e.source.clone()),
            provider: Some(e.provider.clone()),
            ..AgentInfo::default()
        })
        .collect();
    let catalog = Catalog::served(&served);
    let row = r#"login = "codex login --device-auth""#;
    let catalog = catalog.over("codex", row).unwrap_or_default();
    let codex = catalog.by_agent("codex").cloned().unwrap_or_default();
    assert_eq!(codex.login.as_deref(), Some("codex login --device-auth"));
    assert_eq!(codex.config_dir_var.as_deref(), Some("CODEX_HOME"));
    let source = catalog
        .iter()
        .find(|e| e.provider.agent == "codex")
        .map(|e| e.source.as_str());
    assert_eq!(source, Some("app"));
    assert!(catalog.by_id("fake-acp").is_some());
    let shared: Vec<_> = ["opencode", "pi-acp"]
        .iter()
        .filter_map(|id| catalog.by_id(id).map(|p| p.agent.as_str()))
        .collect();
    assert_eq!(shared, ["deepseek", "deepseek"]);
    assert!(
        catalog
            .by_id("deepseek")
            .is_some_and(|p| p.balance.is_some())
    );
    let unknown = catalog
        .clone()
        .over("claude", "logins = \"x\"")
        .err()
        .unwrap_or_default();
    assert!(
        unknown.starts_with("claude: ") && unknown.contains("logins"),
        "{unknown}"
    );
    let added = catalog
        .over("solo", "id = \"solo-acp\"\nagent = \"solo\"")
        .unwrap_or_default();
    assert_eq!(
        added.by_agent("solo").map(|p| p.id.as_str()),
        Some("solo-acp")
    );
}
