use shed_proto::LoginShare;

use crate::record;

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
        deny: Vec::new(),
    };
    let claude = share("claude");
    assert_eq!(claude.0.as_deref(), Some("CLAUDE_CONFIG_DIR"));
    assert_eq!(claude.2, Some(link(&[".credentials.json"], true)));
    let codex = share("codex");
    assert_eq!(
        (codex.0.as_deref(), codex.1.as_deref()),
        (Some("CODEX_HOME"), Some("~/.codex"))
    );
    let instructions = ["AGENTS.md", "AGENTS.override.md"]
        .map(String::from)
        .to_vec();
    let codex_share = LoginShare {
        deny: instructions,
        ..link(&["auth.json"], false)
    };
    assert_eq!(codex.2, Some(codex_share));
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
