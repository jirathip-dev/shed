use shed_proto::{DriverKind, ProxyMode};

use super::record;

#[test]
fn claude_codex_and_antigravity_each_declare_proxy_oauth_and_vm_rules() {
    let claude = record("claude").proxy.expect("claude proxy");
    assert_eq!(claude.paths, ["/v1/"]);
    assert_eq!(claude.mode, ProxyMode::Passthrough);
    assert!(claude.oauth.as_ref().is_some_and(|o| o.keychain));
    assert!(claude.vm.is_some());

    let codex = record("codex").proxy.expect("codex proxy");
    let paths = [
        "/backend-api/codex/",
        "/backend-api/wham/accounts/check",
        "/backend-api/wham/config/",
        "/backend-api/wham/usage",
        "/oauth/token",
    ];
    assert_eq!(codex.paths, paths);
    assert_eq!(
        codex.synthetic_refresh_path.as_deref(),
        Some("/oauth/token")
    );
    assert_eq!(codex.strip, ["chatgpt-account-id"]);
    assert_eq!(
        codex
            .oauth
            .as_ref()
            .and_then(|o| o.account_id_header.as_deref()),
        Some("chatgpt-account-id")
    );
    let vm = codex.vm.expect("codex vm");
    let auth: serde_json::Value = vm.files["auth.json"].parse().expect("JSON");
    assert!(auth["tokens"]["refresh_token"].is_string());
    assert!(
        auth["tokens"].get("account_id").is_none(),
        "Codex would look for it among the account's real workspaces"
    );
    let config: toml::Table = vm.files["config.toml"]
        .replace("{port}", "18765")
        .parse()
        .expect("toml");
    let used = config["model_provider"].as_str().expect("a provider");
    let provider = &config["model_providers"][used];
    let proxied = "http://127.0.0.1:18765/backend-api";
    assert_eq!(config["chatgpt_base_url"].as_str(), Some(proxied));
    assert_eq!(
        provider["base_url"].as_str(),
        Some(format!("{proxied}/codex").as_str())
    );
    assert_eq!(provider["requires_openai_auth"].as_bool(), Some(true));

    for (id, package) in [
        ("claude", "@agentclientprotocol/claude-agent-acp@"),
        ("codex", "@agentclientprotocol/codex-acp@"),
    ] {
        let record = record(id);
        let vm = record.proxy.as_ref().and_then(|p| p.vm.clone());
        let vm = vm.expect("a vm");
        let version = vm.cmd[2].strip_prefix(package).expect("the adapter");
        assert_eq!(vm.cmd[..2], ["npx", "-y"]);
        assert!(
            version.split('.').count() == 3,
            "a pinned version: {version}"
        );
        let picked = record.on_vm().pick(DriverKind::Acp, None, Some("high"));
        let picked = picked.expect("an effort");
        assert_eq!(picked.session_effort.as_deref(), Some("high"), "{id}");
        assert!(picked.args.is_empty(), "{id} ignores arguments");
    }

    let agy = record("antigravity-acp").proxy.expect("antigravity proxy");
    assert_eq!(agy.paths, ["/v1beta/", "/v1/"]);
    assert_eq!(agy.mode, ProxyMode::CloudCode);
    assert!(agy.oauth.is_some());
    assert_eq!(
        agy.vm.as_ref().and_then(|v| v.acp_auth_method.as_deref()),
        Some("gateway")
    );
}

#[test]
fn a_provider_no_variable_points_at_the_proxy_names_none() {
    for (id, vars) in [
        ("claude", true),
        ("codex", false),
        ("antigravity-acp", false),
    ] {
        let proxy = record(id).proxy.expect("a proxy");
        assert_eq!(!proxy.base_url_var.is_empty(), vars, "{id}");
        assert_eq!(!proxy.key_var.is_empty(), vars, "{id}");
    }
}
