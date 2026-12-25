use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use shed_accounts::Store;
use shed_proto::{AccountAdd, ModelsParams};

use super::due;
use crate::models::{file, ls, record};

const HOUR_MS: u64 = 3_600_000;
const NOW: u64 = 2_000_000_000_000;
const RECORD: &str =
    "id = \"key-acp\"\nagent = \"key\"\nconfig_dir_var = \"KEY_HOME\"\ntoken_var = \"KEY_TOKEN\"\n";

struct Lab {
    state: PathBuf,
    config: PathBuf,
}

fn lab(name: &str, installed: &[&str]) -> Lab {
    let dir = crate::temp_dir(&format!("models-{name}"));
    let state = dir.join("state.json");
    let providers = dir.join("providers");
    fs::create_dir_all(&providers).unwrap();
    fs::write(providers.join("key.toml"), RECORD).unwrap();
    let agents: Vec<_> = (installed.iter())
        .map(|id| serde_json::json!({"id": id, "version": "1", "distribution": "binary", "cmd": ["agent"]}))
        .collect();
    let agents = serde_json::json!({ "agents": agents });
    fs::write(crate::agents::file(&state), agents.to_string()).unwrap();
    let catalog = crate::providers::Catalog::load(&providers).0;
    let record = catalog.by_id("key-acp").unwrap();
    let store = Store::beside(&state);
    for (name, token) in [("ready", true), ("out", false)] {
        let token_file = token.then(|| {
            let key = dir.join(format!("{name}.token"));
            fs::write(&key, "sk-test").unwrap();
            fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
            key
        });
        let add = AccountAdd {
            provider: "key".into(),
            name: name.into(),
            folder: None,
            token_file,
            machine: None,
        };
        store.add(record, &add).unwrap();
    }
    let config = dir.join("config.toml");
    Lab { state, config }
}

fn due_at(lab: &Lab, now: u64) -> Vec<(String, String)> {
    let reg = crate::registry::Registry::load(&lab.state, Path::new("shed.sock"), Vec::new());
    let registry = std::sync::Arc::new(std::sync::Mutex::new(reg.unwrap()));
    due(&registry, &lab.config, now)
}

fn key(account: &str) -> Vec<(String, String)> {
    vec![("key-acp".to_owned(), account.to_owned())]
}

#[test]
fn the_probe_is_due_for_an_installed_agent_s_ready_account_with_no_or_a_day_old_record() {
    let lab = lab("due", &["key-acp"]);
    assert_eq!(
        due_at(&lab, NOW),
        key("ready"),
        "missing: due, signed out never"
    );
    let pair = [["m1".to_owned(), "M1".to_owned()]];
    let at = NOW - 23 * HOUR_MS;
    record(&lab.state, ("key-acp", "ready"), &pair, at).unwrap();
    assert_eq!(due_at(&lab, NOW), Vec::new(), "seen 23 h ago: fresh");
    assert_eq!(due_at(&lab, at + 24 * HOUR_MS), key("ready"), "24 h: stale");
    fs::write(&lab.config, "[models]\nprobe = false\n").unwrap();
    assert_eq!(due_at(&lab, NOW + 48 * HOUR_MS), Vec::new(), "switched off");
    fs::write(&lab.config, "[models]\nprobe = true\n").unwrap();
    assert_eq!(
        due_at(&lab, NOW + 48 * HOUR_MS),
        key("ready"),
        "switched on"
    );
}

#[test]
fn an_agent_that_is_not_installed_is_never_probed() {
    let lab = lab("not-installed", &["other-acp"]);
    assert_eq!(due_at(&lab, NOW), Vec::new());
}

#[test]
fn a_missing_or_unreadable_file_reads_as_empty_and_the_next_report_writes_it_whole() {
    let lab = lab("unreadable", &[]);
    let all = |state: &Path| ls(state, &ModelsParams::default(), NOW);
    assert_eq!(all(&lab.state), Vec::new());
    fs::write(file(&lab.state), "{not json").unwrap();
    assert_eq!(all(&lab.state), Vec::new());
    let pair = [["m1".to_owned(), "M1".to_owned()]];
    record(&lab.state, ("key-acp", "ready"), &pair, NOW - 90_000).unwrap();
    let rows = all(&lab.state);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows.first().map(|r| (r.seen, r.age_secs)),
        Some((NOW - 90_000, 90))
    );
}
