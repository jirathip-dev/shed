use shed_catalog::Catalog;

use crate::{host, keys, words};

#[test]
fn a_host_file_sets_its_keys_over_the_built_in_record_and_a_bad_one_is_skipped() {
    let (catalog, bad) = Catalog::load(&host());
    let claude = catalog.by_id("claude-acp").cloned().unwrap_or_default();
    assert_eq!(
        claude.limit_hit("you are out of tokens until 5pm."),
        Some(("you are out of tokens until 5pm.", Some("5pm".to_owned())))
    );
    assert_eq!(
        claude.auth_failure("OAuth session expired"),
        Some("OAuth session expired")
    );
    assert_eq!(
        claude.auth_failure("Authentication required"),
        Some("Authentication required")
    );
    let codex = catalog.by_id("codex-acp").map(|p| p.limit.clone());
    assert_eq!(codex, Some(words(&["hit your usage limit"])));
    let file = host().join("fake.toml").display().to_string();
    let fake = catalog
        .iter()
        .find(|e| e.provider.id == "fake-acp")
        .map(|e| e.source.as_str());
    assert_eq!(fake, Some(file.as_str()));
    assert!(catalog.by_id("new-acp").is_none());
    let keyed = catalog.by_id("keyed").map(|p| p.token_var.as_deref());
    assert_eq!(keyed, Some(Some("KEYED_API_KEY")));
    let named: Vec<_> = bad
        .iter()
        .filter_map(|b| b.split(".toml: ").next())
        .collect();
    let want = ["codex", "empty", "new"].map(|n| host().join(n).display().to_string());
    assert_eq!(named, want, "{bad:?}");
    assert!(
        bad.iter().any(|b| b.ends_with(".toml: empty: [execute] command_keys and cwd_keys each need one key or more, none empty")),
        "{bad:?}"
    );
    assert_eq!(claude.execute, Some(keys(&["Shell"], &["Dir"])));
}
