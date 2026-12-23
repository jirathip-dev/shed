use serde_json::{Value, json};
use shed_server::Paths;

use super::{fake_agent, ok};
use crate::common::{Server, temp_dir};

#[test]
fn a_session_s_capabilities_are_its_handshake_s_over_its_record_s() {
    let dir = temp_dir("acp-capabilities");
    let providers = Paths::in_dir(&dir).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    let record = "id = \"fake\"\n[capabilities]\nimages = false\nresume = true\nfork = true\nsteer = false\n";
    std::fs::write(providers.join("fake.toml"), record).expect("write the record");
    let _server = Server::start(&dir);
    let agent = fake_agent();
    let agent = agent.to_str().expect("utf-8");
    let rich = [
        "--prompt-caps",
        "image,audio,embeddedContext",
        "--sessions",
        "--effort-option",
    ];
    let capabilities = |name: &str, args: &[&str]| {
        let run = [
            "run", "--name", name, "--acp", "fake", "--", "python3", agent,
        ];
        ok(&dir, &[&run[..], args].concat());
        let ready = [
            "wait",
            name,
            "--output",
            "ACP session ready",
            "--timeout",
            "60",
        ];
        ok(&dir, &ready);
        let info: Value = serde_json::from_str(&ok(&dir, &["get", name])).expect("JSON");
        info["session"]["capabilities"].clone()
    };
    assert_eq!(
        capabilities("rich", &rich),
        json!({"images": true, "audio": true, "embedded_context": true, "resume": true,
            "fork": false, "close": true, "steer": false, "mode": false, "effort": true,
            "model": true, "mcp_http": false, "mcp_sse": false})
    );
    assert_eq!(
        capabilities("bare", &[]),
        json!({"images": false, "audio": false, "embedded_context": false, "resume": false,
            "fork": false, "close": false, "steer": false, "mode": false, "model": true,
            "mcp_http": false, "mcp_sse": false}),
        "the handshake's off wins over the record's on; effort and compact are unknown"
    );
}
