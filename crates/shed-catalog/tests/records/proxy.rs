use crate::record;

#[test]
fn claude_proxies_only_its_api_paths_and_codex_has_no_proxy() {
    let c = record("claude");
    assert_eq!(c.proxy.map(|p| p.paths), Some(vec!["/v1/".to_owned()]));
    assert!(record("codex").proxy.is_none());
}
