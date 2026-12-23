use serde_json::Value;

use super::{shed, text};
use crate::common::{Server, temp_dir};

#[test]
fn agents_json_shows_each_record_s_config_variable_and_sign_in_share() {
    let home = temp_dir("login-share");
    let h = home.to_str().expect("utf-8");
    let _server = Server::with_env(&home, "3600", &[("HOME", h)]);
    let out = shed(&home, &["--dir", h, "--json", "agents"]);
    assert!(out.status.success(), "{out:?}");
    let agents: Vec<Value> = serde_json::from_str(&text(&out)).expect("JSON");
    let provider = |id: &str| {
        let agent = agents.iter().find(|a| a["id"] == id);
        agent.map(|a| a["provider"].clone()).unwrap_or_default()
    };
    let claude = provider("claude-acp");
    assert_eq!(claude["config_dir_var"], "CLAUDE_CONFIG_DIR");
    assert_eq!(claude["login_share"]["link"][0], ".credentials.json");
    assert_eq!(claude["login_share"]["keychain_token"], true);
    let codex = provider("codex-acp");
    assert_eq!(codex["config_dir_var"], "CODEX_HOME");
    assert_eq!(codex["login_share"]["link"][0], "auth.json");
    let agy = provider("antigravity-acp");
    assert_eq!(agy["config_dir_var"], "GEMINI_HOME");
    assert_eq!(
        agy["login_share"]["link"][0],
        "antigravity-acp/acp_token.json"
    );
    let copilot = provider("copilot-365");
    assert_eq!(copilot["login"], "copilot-chat login");
    assert!(copilot["config_dir_var"].is_null() && copilot["login_share"].is_null());
}
