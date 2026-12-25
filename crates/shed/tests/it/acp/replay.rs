use std::path::{Path, PathBuf};

use serde_json::Value;
use shed_host::Paths;

use super::golden::golden;
use super::ok;
use crate::common::{Server, eventually, temp_dir};

const KINDS: [&str; 4] = ["plain", "tools", "error", "interrupted"];
const SOURCES: [(&str, &str); 3] = [
    ("acp-claude", "claude-acp"),
    ("acp-codex", "codex-acp"),
    ("stream-claude", "claude-acp"),
];

fn recorded() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/recorded")
}

fn fixtures() -> Vec<PathBuf> {
    let files = std::fs::read_dir(recorded()).expect("the recorded fixtures");
    let mut files: Vec<_> = files.map(|f| f.expect("an entry").path()).collect();
    files.sort();
    files
}

fn header(fixture: &Path) -> Value {
    let text = std::fs::read_to_string(fixture).expect("a fixture");
    let first = text.lines().next().expect("a header line");
    let line: Value = serde_json::from_str(first).expect("JSON");
    line["recorded"].clone()
}

fn replay(dir: &Path, (fixture, lane): (&Path, &str), id: &str, stream: bool) {
    let stem = fixture
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("a name");
    let name = lane;
    let head = header(fixture);
    let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/replay.py");
    let label = format!("run={name}");
    let run = ["run", "--name", name, "--label", &label, "--acp", id];
    let file = fixture.to_str().expect("utf-8");
    let cmd = ["--policy", "allow", "--", "python3"];
    let adapter = if stream { "claude-agent-acp" } else { "" };
    let args = [agent.to_str().expect("utf-8"), file, adapter];
    let args = args.iter().filter(|a| !a.is_empty());
    let args: Vec<&str> = [&run[..], &cmd]
        .concat()
        .into_iter()
        .chain(args.copied())
        .collect();
    ok(dir, &args);
    let ready = [
        "wait",
        name,
        "--output",
        "ACP session ready",
        "--timeout",
        "60",
    ];
    ok(dir, &ready);
    ok(
        dir,
        &["send", name, head["prompt"].as_str().expect("a prompt")],
    );
    let events = || ok(dir, &["read", name, "--events", "--json"]);
    if head["kind"] == "interrupted" {
        eventually("the tool call", || events().contains("\"tool_call\""));
        ok(dir, &["cancel", name]);
    }
    let errored = || {
        let info: Value = serde_json::from_str(&ok(dir, &["get", name])).expect("JSON");
        info["reported"]["state"] == "error"
    };
    eventually("the turn's end", || {
        events().contains("\"event\":\"reply\"") || errored()
    });
    let read: Value = serde_json::from_str(&events()).expect("a read result");
    let lines = read["events"].as_array().expect("events").iter().map(|e| {
        let mut e = e.clone();
        if e["event"] == "session" && stream {
            e["id"] = "minted".into();
        }
        for at in ["/read_at", "/usage/read_at"] {
            if let Some(at) = e.pointer_mut(at) {
                *at = 0.into();
            }
        }
        for at in ["/stats/turn", "/stats/total"] {
            if let Some(stats) = e.pointer_mut(at).and_then(Value::as_object_mut) {
                stats.remove("output_rate");
            }
        }
        e.to_string() + "\n"
    });
    golden(
        &format!("recorded/{stem}.events.jsonl"),
        &lines.collect::<String>(),
    );
}

#[test]
fn every_recorded_turn_replays_through_its_driver_to_the_events_it_gave_before() {
    let acp = temp_dir("rpa");
    let stream = temp_dir("rps");
    let providers = Paths::in_dir(&stream).providers();
    std::fs::create_dir_all(&providers).expect("providers dir");
    std::fs::write(providers.join("claude.toml"), "driver = \"stream\"\n").expect("stream on");
    let _servers = (Server::start(&acp), Server::start(&stream));
    for (n, fixture) in fixtures().iter().enumerate() {
        let name = fixture
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("a name");
        let (source, id) = SOURCES
            .iter()
            .find(|(s, _)| name.starts_with(&format!("{s}-")))
            .expect("a known source");
        let on_stream = source.starts_with("stream-");
        replay(
            if on_stream { &stream } else { &acp },
            (fixture, &format!("r{n}")),
            id,
            on_stream,
        );
    }
}

#[test]
fn each_source_has_every_turn_kind_named_by_its_cli_version_and_no_private_data() {
    let names: Vec<String> = fixtures()
        .iter()
        .filter_map(|f| Some(f.file_name()?.to_str()?.to_owned()))
        .collect();
    let mut want: Vec<String> = SOURCES
        .iter()
        .flat_map(|(s, _)| KINDS.map(|k| format!("{s}-{k}.jsonl")))
        .collect();
    want.sort();
    assert_eq!(names, want);
    for fixture in fixtures() {
        let head = header(&fixture);
        let given = |k: &str| head[k].as_str().is_some_and(|v| !v.is_empty());
        assert!(given("cli") && given("version"), "{}", fixture.display());
        let text = std::fs::read_to_string(&fixture).expect("a fixture");
        let found = private(&text);
        assert!(found.is_empty(), "{}: {found:?}", fixture.display());
    }
}

pub(super) fn private(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for at in [
        "/Users/",
        "/private/",
        "/var/folders/",
        "-Users-",
        "/accounts/",
        ".local\"",
        ".ts.net",
    ] {
        found.extend(text.contains(at).then(|| at.to_owned()));
    }
    for at in text.match_indices("/home/").map(|(i, _)| i + 6) {
        let rest = text.get(at..).unwrap_or_default();
        if !rest.starts_with("user") {
            found.push(rest.chars().take(20).collect());
        }
    }
    for token in ["sk-", "ghp_", "gho_", "AIza", "ya29.", "eyJ"] {
        let hit = text.match_indices(token).any(|(i, _)| {
            let rest = text.get(i + token.len()..).unwrap_or_default();
            rest.chars().take_while(char::is_ascii_alphanumeric).count() >= 12
        });
        found.extend(hit.then(|| token.to_owned()));
    }
    for (i, _) in text.match_indices('@') {
        let rest = text.get(i + 1..).unwrap_or_default();
        let domain: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
            .collect();
        if domain.contains('.') && domain != "example.com" {
            found.push(format!("@{domain}"));
        }
    }
    found.extend(uuids(text).filter(|u| !u.starts_with("00000000-0000-4000-8000-")));
    found
}

fn uuids(text: &str) -> impl Iterator<Item = String> + '_ {
    let groups = [8, 4, 4, 4, 12];
    text.char_indices().filter_map(move |(i, _)| {
        let word: String = text.get(i..)?.chars().take(36).collect();
        let parts: Vec<&str> = word.split('-').collect();
        let fits = parts.len() == 5
            && parts
                .iter()
                .zip(groups)
                .all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()));
        let starts = i == 0 || !text.get(..i)?.ends_with(|c: char| c.is_ascii_hexdigit());
        (fits && starts).then_some(word)
    })
}
