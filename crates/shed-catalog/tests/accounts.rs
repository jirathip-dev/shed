use shed_catalog::Catalog;
use shed_proto::{LoginShare, Provider, Status, Usage, Window};

fn record(agent: &str) -> Provider {
    Catalog::built_in()
        .by_agent(agent)
        .cloned()
        .unwrap_or_default()
}

fn status(signed_in: bool, line: &str, who: Option<&str>) -> Status {
    Status {
        signed_in,
        line: line.to_owned(),
        who: who.map(str::to_owned),
    }
}

#[test]
fn claude_status_from_its_json() {
    let c = record("claude");
    let read = |ok, stdout: &str| c.read_status(ok, stdout, "");
    assert_eq!(
        read(
            true,
            r#"{"loggedIn": true, "authMethod": "claude.ai", "email": "o@example.com"}"#
        ),
        status(
            true,
            "signed in · claude.ai (o@example.com)",
            Some("o@example.com")
        )
    );
    assert_eq!(
        read(true, r#"{"loggedIn": true, "orgName": "Acme"}"#),
        status(true, "signed in", Some("Acme"))
    );
    assert_eq!(
        read(false, r#"{"loggedIn": false, "authMethod": "none"}"#),
        status(false, "signed out", None)
    );
    assert_eq!(
        read(true, r#"{"a": 1}"#),
        status(true, "status unknown", None)
    );
    assert_eq!(
        read(true, "Logged in\n as owner"),
        status(true, "Logged in as owner", None)
    );
}

#[test]
fn a_record_without_status_read_is_its_exit_and_output() {
    let c = record("codex");
    assert_eq!(
        c.read_status(true, "  Logged in\n  as owner", ""),
        status(true, "Logged in as owner", None)
    );
    assert_eq!(
        c.read_status(false, "", "not signed in\n"),
        status(false, "not signed in", None)
    );
    assert_eq!(c.read_usage("Current session: 4% used", 0), None);
}

#[test]
fn claude_usage_from_its_probe_lines() {
    let c = record("claude");
    let now = 1_796_000_000;
    let window = |id: &str, used_pct, resets_at| Window {
        id: id.to_owned(),
        used_pct,
        resets_at,
    };
    let out = "5h window: 100% used, resets 2026-12-01T05:00:00Z\n\
               7d window: 41% used, resets 2026-12-07T01:59:59.719819+00:00\n\
               extra usage: in use\n";
    assert_eq!(
        c.read_usage(out, now),
        Some(Usage {
            windows: vec![
                window("5h", 100, Some(1_796_101_200)),
                window("7d", 41, Some(1_796_608_799))
            ],
            read_at: now,
            extra: Some(true),
        })
    );
    let quiet = c.read_usage("7d window: 41% used, resets \n", now);
    assert_eq!(
        quiet.map(|u| (u.windows, u.extra)),
        Some((vec![window("7d", 41, None)], Some(false)))
    );
    assert_eq!(c.read_usage("extra usage: in use", now), None);
    assert_eq!(c.read_usage("", now), None);
}

#[test]
fn the_records_carry_the_account_keys() {
    let c = record("claude");
    assert!(c.setup_files.iter().any(|f| f == "settings.json"));
    assert_eq!(c.scrub, ["CLAUDE_CODE_OAUTH_TOKEN"]);
    assert_eq!(c.token.map(|t| t.days), Some(365));
    assert_eq!(c.proxy.map(|p| p.paths), Some(vec!["/v1/".to_owned()]));
    let gemini = record("gemini");
    assert_eq!(gemini.config_dir_var.as_deref(), Some("GEMINI_CLI_HOME"));
    assert_eq!(gemini.login.as_deref(), Some("gemini"));
    let codex = record("codex");
    assert!(codex.proxy.is_none() && codex.status_read.is_none());
    let agy = record("antigravity-acp");
    assert_eq!(agy.id, "antigravity-acp");
    assert_eq!(agy.config_dir_var.as_deref(), Some("GEMINI_HOME"));
    assert_eq!(agy.model_env.as_deref(), Some("AGY_ACP_DEFAULT_MODEL"));
    assert_eq!(
        agy.env
            .get("AGY_ACP_FORCE_FILE_STORAGE")
            .map(String::as_str),
        Some("1")
    );
    assert!(agy.logout.is_none() && agy.token_var.is_none() && agy.usage.is_none());
    let line = "Usage Limit Reached\n\nYou have reached your current quota for this period. Your limit will reset in 4 hours.";
    let hit = agy.limit_hit(line).map(|h| h.1);
    assert_eq!(hit, Some(Some("4 hours".to_owned())));
}

#[test]
fn deepseek_is_only_a_key_and_its_balance_reads_from_the_answer() {
    let d = record("deepseek");
    assert!(d.config_dir_var.is_none() && d.login.is_none());
    assert_eq!(d.token_var.as_deref(), Some("DEEPSEEK_API_KEY"));
    let answer = r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"110.00","granted_balance":"10.00","topped_up_balance":"100.00"}]}"#;
    let read = d.read_balance(answer, 900).expect("a reading");
    assert_eq!(
        (read.currency.as_str(), read.total, read.read_at),
        ("CNY", 110.0, 900)
    );
    let number = r#"{"balance_infos":[{"currency":"USD","total_balance":2.5}]}"#;
    assert_eq!(d.read_balance(number, 1).map(|b| b.total), Some(2.5));
    for bad in [
        "",
        r#"{"balance_infos":[]}"#,
        r#"{"balance_infos":[{"currency":"USD","total_balance":"n/a"}]}"#,
    ] {
        assert_eq!(d.read_balance(bad, 1), None, "{bad}");
    }
    assert_eq!(record("claude").read_balance(answer, 1), None);
}

#[test]
fn a_persona_s_config_folder_shares_only_the_sign_in() {
    let share = |agent: &str| {
        let r = record(agent);
        (r.config_dir_var, r.default_folder, r.login_share)
    };
    let link = |paths: &[&str], keychain_token| LoginShare {
        link: paths.iter().map(|&p| p.to_owned()).collect(),
        copy: Vec::new(),
        keychain_token,
    };
    let claude = share("claude");
    assert_eq!(claude.0.as_deref(), Some("CLAUDE_CONFIG_DIR"));
    assert_eq!(claude.2, Some(link(&[".credentials.json"], true)));
    let codex = share("codex");
    assert_eq!(
        (codex.0.as_deref(), codex.1.as_deref()),
        (Some("CODEX_HOME"), Some("~/.codex"))
    );
    assert_eq!(codex.2, Some(link(&["auth.json"], false)));
    let agy = share("antigravity-acp");
    assert_eq!(
        (agy.0.as_deref(), agy.1.as_deref()),
        (Some("GEMINI_HOME"), Some("~/.gemini"))
    );
    assert_eq!(
        agy.2,
        Some(link(&["antigravity-acp/acp_token.json"], false))
    );
    let copilot = record("copilot-365");
    assert_eq!(copilot.login.as_deref(), Some("copilot-chat login"));
    assert!(copilot.config_dir_var.is_none() && copilot.login_share.is_none());
}
