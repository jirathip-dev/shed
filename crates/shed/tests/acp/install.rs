use std::os::unix::net::UnixStream;
use std::process::Command;

use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::Paths;
use shed_server::proto::{ErrorCode, Method};

use crate::common::{Server, eventually, temp_dir};
use crate::{ok, registry, shed};

#[test]
fn registry_installs_pinned_agents_from_a_fixture() {
    let dir = temp_dir("acp-registry");
    let reg = registry(&dir);
    let reg = reg.to_str().expect("utf-8");
    let installed = ok(&dir, &["agents", "add", "fake", "--registry", reg]);
    assert_eq!(installed, "installed fake 0.1.0 (binary)\n");
    let agent = dir.join("agents/fake/0.1.0/fake-acp");
    assert!(agent.is_file(), "{} unpacked", agent.display());
    ok(&dir, &["agents", "add", "npx-agent", "--registry", reg]);
    ok(&dir, &["agents", "add", "uvx-agent", "--registry", reg]);
    let npx_bin = dir.join("agents/npx-agent/1.2.3/node_modules/npx-agent/bin.js");
    let ran = Command::new("node")
        .arg(&npx_bin)
        .output()
        .expect("node runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "npx-agent ran\n");
    let list: Value = serde_json::from_str(&ok(&dir, &["--json", "agents"])).expect("JSON");
    let cmds: Vec<(&str, &Value)> = list
        .as_array()
        .expect("a list")
        .iter()
        .filter(|a| a["installed"].is_object())
        .map(|a| (a["id"].as_str().expect("id"), &a["installed"]["cmd"]))
        .collect();
    assert_eq!(
        cmds,
        [
            ("fake", &json!([agent])),
            (
                "npx-agent",
                &json!(["env", "NO_UPDATE=1", "node", npx_bin, "--acp"])
            ),
            ("uvx-agent", &json!(["uvx", "uvx-agent==0.4.0"])),
        ]
    );

    let again = shed(&dir, &["agents", "add", "fake", "--registry", reg]);
    assert!(!again.status.success());
    let err = String::from_utf8_lossy(&again.stderr);
    assert!(
        err.contains("fake is installed at 0.1.0; rm it first"),
        "{err}"
    );
    let bad = shed(&dir, &["agents", "add", "bad-sum", "--registry", reg]);
    assert!(String::from_utf8_lossy(&bad.stderr).contains("sha256 mismatch"));
    let missing = shed(&dir, &["agents", "add", "nope", "--registry", reg]);
    assert!(String::from_utf8_lossy(&missing.stderr).contains("no agent \"nope\""));
    for (id, says) in [
        ("no-bin", "no-bin.tgz: no bin to run"),
        ("npx-missing", "missing.tgz\"] failed"),
    ] {
        let failed = shed(&dir, &["agents", "add", id, "--registry", reg]);
        assert!(!failed.status.success());
        let err = String::from_utf8_lossy(&failed.stderr);
        assert!(err.contains("agents: ") && err.contains(says), "{err}");
        assert!(!ok(&dir, &["agents"]).contains(id));
    }

    assert_eq!(
        ok(&dir, &["agents", "rm", "fake"]),
        "removed fake 0.1.0 (binary)\n"
    );
    assert!(!dir.join("agents/fake").exists());
    assert!(ok(&dir, &["agents"]).starts_with("npx-agent 1.2.3 (npx)  env NO_UPDATE=1 node"));
    ok(&dir, &["agents", "rm", "npx-agent"]);
    assert!(!dir.join("agents/npx-agent").exists());
}

#[test]
fn agents_show_the_record_or_registry_name_and_icon() {
    let dir = temp_dir("acp-names");
    let reg = registry(&dir);
    let reg = reg.to_str().expect("utf-8");
    let file = dir.join("agents.json");
    let old = r#"{"agents": [{"id": "lister", "version": "0.0.9", "distribution": "binary", "cmd": ["/old/lister"]}]}"#;
    std::fs::write(&file, old).expect("an old agents.json");
    let gone = dir.join("gone.json");
    let offline = shed(
        &dir,
        &[
            "agents",
            "add",
            "fake",
            "--registry",
            gone.to_str().expect("utf-8"),
        ],
    );
    assert!(!offline.status.success());
    assert_eq!(std::fs::read_to_string(&file).expect("agents.json"), old);

    let records = dir.join("providers");
    std::fs::create_dir_all(&records).expect("providers dir");
    std::fs::write(records.join("fake.toml"), "name = \"Mine\"\n").expect("record");
    let local = "name = \"Local\"\nicon = \"data:image/svg+xml,<svg/>\"\n";
    std::fs::write(records.join("local-agent.toml"), local).expect("record");
    ok(&dir, &["agents", "add", "fake", "--registry", reg]);
    ok(&dir, &["agents", "add", "uvx-agent", "--registry", reg]);

    let list: Value = serde_json::from_str(&ok(&dir, &["--json", "agents"])).expect("JSON");
    let shown = |id: &str| {
        let a = (list.as_array().expect("a list").iter())
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("{id} listed"));
        (a["name"].clone(), a["icon"].clone(), a["installed"].clone())
    };
    let (name, icon, fake) = shown("fake");
    assert_eq!(
        (name, icon),
        (json!("Mine"), json!("https://example.com/fake.svg"))
    );
    assert_eq!(
        (&fake["name"], &fake["icon"]),
        (&json!("Fake Agent"), &json!("https://example.com/fake.svg"))
    );
    let (name, icon, lister) = shown("lister");
    assert_eq!(
        (name, icon),
        (json!("Lister"), json!("https://example.com/lister.svg"))
    );
    assert_eq!(
        (&lister["version"], &lister["cmd"]),
        (&json!("0.0.9"), &json!(["/old/lister"]))
    );
    let (name, icon, _) = shown("local-agent");
    assert_eq!(
        (name, icon),
        (json!("Local"), json!("data:image/svg+xml,<svg/>"))
    );
    let (name, icon, uvx) = shown("uvx-agent");
    assert_eq!(
        (name, icon, &uvx["name"]),
        (Value::Null, Value::Null, &Value::Null)
    );

    let text = ok(&dir, &["agents"]);
    assert!(
        text.contains("  name=Mine  icon=https://example.com/fake.svg\n"),
        "{text}"
    );
    assert!(text.contains("uvx uvx-agent==0.4.0\n"), "{text}");
}

#[test]
fn agents_json_carries_each_records_execute_keys_and_an_override_replaces_them() {
    let dir = temp_dir("acp-execute");
    let records = dir.join("providers");
    std::fs::create_dir_all(&records).expect("providers dir");
    let over = "[execute]\ncommand_keys = [\"Shell\"]\ncwd_keys = [\"Dir\"]\n";
    std::fs::write(records.join("claude.toml"), over).expect("record");
    let list: Value = serde_json::from_str(&ok(&dir, &["--json", "agents"])).expect("JSON");
    let execute = |id: &str| {
        let a = (list.as_array().expect("a list").iter())
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("{id} listed"));
        a["provider"].get("execute").cloned()
    };
    assert_eq!(
        execute("claude-acp"),
        Some(json!({"command_keys": ["Shell"], "cwd_keys": ["Dir"]}))
    );
    assert_eq!(
        execute("antigravity-acp"),
        Some(json!({"command_keys": ["CommandLine"], "cwd_keys": ["Cwd"]}))
    );
    assert_eq!(execute("deepseek"), None);
}

#[test]
fn agents_install_runs_add_for_a_local_client_and_refuses_a_link() {
    let dir = temp_dir("acp-agents-install");
    let reg = registry(&dir);
    let _server = Server::start(&dir);
    let socket = Paths::in_dir(&dir).socket;
    let params = json!({"id": "fake", "registry": reg});
    let stream = UnixStream::connect(&socket).expect("connect");
    let mut linked = Conn::over_link(stream).expect("a link's hello");
    let refused = linked.call::<_, Value>(Method::AgentsInstall, &params);
    assert_eq!(
        refused.expect_err("refused").code(),
        Some(ErrorCode::LocalOnly)
    );
    let mut local = Conn::connect(&socket).expect("connect");
    let none = local.call::<_, Value>(Method::Get, &json!({"name": "agents-install-fake"}));
    assert_eq!(
        none.expect_err("no terminal").code(),
        Some(ErrorCode::NoSuchTerminal)
    );
    assert!(!dir.join("agents").exists() && !ok(&dir, &["agents"]).contains("fake"));

    let started: Value = local
        .call(Method::AgentsInstall, &params)
        .expect("installs");
    assert_eq!(started["name"], "agents-install-fake", "{started}");
    let done = |version: &str| {
        let exited = || {
            let info: Value =
                serde_json::from_str(&ok(&dir, &["--json", "get", "agents-install-fake"]))
                    .expect("JSON");
            matches!(info["flow"]["state"].as_str(), Some("exited" | "gone"))
                .then(|| info["exit"].clone())
        };
        eventually("the install's exit", || exited().is_some());
        assert_eq!(exited(), Some(json!(0)));
        let shown = ok(&dir, &["read", "agents-install-fake"]);
        assert!(
            shown.contains(&format!("installed fake {version} (binary)")),
            "{shown}"
        );
        shown
    };
    let shown = done("0.1.0");
    assert!(
        shown.contains("reading ") && shown.contains("downloading file://"),
        "{shown}"
    );
    assert!(dir.join("agents/fake/0.1.0/fake-acp").is_file());

    let mut listed: Value =
        serde_json::from_slice(&std::fs::read(&reg).expect("registry")).expect("JSON");
    listed["agents"][0]["version"] = "0.2.0".into();
    std::fs::write(&reg, listed.to_string()).expect("write the registry");
    let _: Value = local.call(Method::AgentsInstall, &params).expect("updates");
    done("0.2.0");
    assert!(dir.join("agents/fake/0.2.0/fake-acp").is_file());
    assert!(!dir.join("agents/fake/0.1.0").exists());
    assert!(ok(&dir, &["agents"]).starts_with("fake 0.2.0 (binary)"));
}
