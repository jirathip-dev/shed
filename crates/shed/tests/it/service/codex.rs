use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use serde_json::{Value, json};

use super::{shed, text, unaged};
use crate::common::{Server, temp_dir};

const FAKE: &str = "#!/bin/sh\n\
case \"$*\" in 'login status') echo 'Logged in using ChatGPT'; exit 0 ;; app-server) ;; *) exit 2 ;; esac\n\
while read -r line; do case $line in *'\"id\":2,'*) cat \"$CODEX_HOME/rate-limits.json\" ;; esac; done\n";

fn run(home: &Path, args: &[&str]) -> String {
    let d = home.to_str().expect("utf-8");
    let out = shed(home, &[&["--dir", d], args].concat());
    assert!(out.status.success(), "{args:?}: {out:?}");
    text(&out)
}

fn windows(home: &Path) -> Value {
    let out = run(home, &["--json", "account", "status", "codex", "work"]);
    let status: Value = serde_json::from_str(&out).expect("JSON");
    status["usage"]["windows"].clone()
}

#[test]
fn codex_reads_its_windows_from_the_app_server_in_the_account_s_folder() {
    let home = temp_dir("codex-usage");
    let bin = home.join(".config/nvm/versions/node/v22.23.2/bin");
    std::fs::create_dir_all(&bin).expect("bin");
    let codex = bin.join("codex");
    std::fs::write(&codex, FAKE).expect("fake codex");
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let stale = home.join(".local/bin");
    std::fs::create_dir_all(&stale).expect("stale");
    std::os::unix::fs::symlink(home.join("gone"), stale.join("codex")).expect("link");
    let path = format!("{}:/usr/bin:/bin", stale.display());
    let h = home.to_str().expect("utf-8");
    let _server = Server::with_env(&home, "3600", &[("HOME", h), ("PATH", &path)]);
    run(&home, &["account", "add", "codex", "work"]);

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codex-rate-limits.json");
    let recorded = std::fs::read_to_string(fixture).expect("fixture");
    let answer = home.join("accounts/codex/work/rate-limits.json");
    std::fs::write(&answer, &recorded).expect("answer");
    assert_eq!(
        windows(&home),
        json!([{"id": "30d", "used_pct": 1, "resets_at": 1_798_015_615_u64}])
    );

    let plus = recorded
        .replacen(
            r#""usedPercent":1,"windowDurationMins":43200"#,
            r#""usedPercent":83,"windowDurationMins":300"#,
            1,
        )
        .replacen(
            r#""secondary":null"#,
            r#""secondary":{"usedPercent":4,"windowDurationMins":10080,"resetsAt":4101116400}"#,
            1,
        )
        .replacen("1798015615", "4100605200", 1);
    std::fs::write(&answer, plus).expect("answer");
    assert_eq!(
        windows(&home),
        json!([
            {"id": "5h", "used_pct": 83, "resets_at": 4_100_605_200_u64},
            {"id": "7d", "used_pct": 4, "resets_at": 4_101_116_400_u64}
        ])
    );
    let ls = unaged(&run(&home, &["account", "ls"]));
    assert!(
        ls.contains("codex/work  signed_in  ago  -  5h 83%,7d 4%"),
        "{ls}"
    );

    let reordered = r#"{"result":{"rateLimitsByLimitId":{"other":{"primary":{"usedPercent":99,"windowDurationMins":43200,"resetsAt":1799999999}}},"rateLimits":{"primary":{"usedPercent":12.6,"windowDurationMins":10080,"resetsAt":1798200000},"secondary":{"usedPercent":50,"windowDurationMins":300,"resetsAt":1798050000}}},"id":2}"#;
    std::fs::write(&answer, format!("{reordered}\n")).expect("answer");
    assert_eq!(
        windows(&home),
        json!([
            {"id": "5h", "used_pct": 50, "resets_at": 1_798_050_000_u64},
            {"id": "7d", "used_pct": 13, "resets_at": 1_798_200_000_u64}
        ])
    );
}
