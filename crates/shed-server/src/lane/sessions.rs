use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use shed_core::clock;
use shed_proto::{SessionRecord, SessionsLsParams};

pub(crate) const BRIEF: Duration = Duration::from_millis(100);

fn file(state: &Path, id: &str, ext: &str) -> PathBuf {
    let name: String = (id.bytes())
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' => char::from(b).into(),
            b => format!("%{b:02X}"),
        })
        .collect();
    state
        .with_file_name("sessions")
        .join(format!("{name}.{ext}"))
}

/// The transcript of session `id` of the server whose state file is `state`.
#[must_use]
pub fn transcript(state: &Path, id: &str) -> PathBuf {
    file(state, id, "jsonl")
}

fn folder(path: &Path) -> io::Result<()> {
    let dir = path.parent().unwrap_or(path);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

pub(crate) fn mcp(state: &Path, id: &str) -> PathBuf {
    file(state, id, "mcp.json")
}

pub(crate) fn create(path: &Path, append: bool) -> io::Result<File> {
    folder(path)?;
    let mut open = fs::OpenOptions::new();
    open.create(true).mode(0o600);
    if append {
        open.append(true).open(path)
    } else {
        open.write(true).truncate(true).open(path)
    }
}

pub(super) fn alone(state: &Path, id: &str) -> Option<File> {
    let own = File::open(transcript(state, id)).ok()?;
    own.lock().ok().map(|()| own)
}

pub(crate) fn read(state: &Path, id: &str) -> Option<SessionRecord> {
    serde_json::from_slice(&fs::read(file(state, id, "json")).ok()?).ok()
}

pub(crate) fn write(state: &Path, record: &SessionRecord) -> io::Result<()> {
    let path = file(state, &record.id, "json");
    let tmp = path.with_extension("json.tmp");
    let mut f = io::BufWriter::new(create(&tmp, false)?);
    serde_json::to_writer(&mut f, record)?;
    f.write_all(b"\n")?;
    f.flush()?;
    fs::rename(&tmp, path)
}

pub(super) fn title(prompt: &str) -> String {
    prompt
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(80)
        .collect()
}

pub fn list(state: &Path) -> io::Result<Vec<SessionRecord>> {
    let dir = state.with_file_name("sessions");
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let paths = entries.flatten().map(|e| e.path());
    let records = paths.filter(|p| p.extension().is_some_and(|e| e == "json"));
    let mut all: Vec<SessionRecord> = records
        .filter_map(|p| serde_json::from_slice(&fs::read(p).ok()?).ok())
        .collect();
    for record in &mut all {
        record.transcript = Some(transcript(state, &record.id));
    }
    all.sort_by_key(|r| std::cmp::Reverse(r.updated));
    Ok(all)
}

/// The sessions `list` gives that pass every filter of `p`, their saved tools' plain values hidden.
pub fn find(state: &Path, p: &SessionsLsParams) -> io::Result<Vec<SessionRecord>> {
    let mut all = list(state)?;
    all.retain(|r| p.keeps(r));
    for tools in all.iter_mut().filter_map(|r| r.tools.as_mut()) {
        crate::tools::registry::redact_tools(tools);
    }
    Ok(all)
}

pub(crate) fn stamp(
    state: &Path,
    id: &str,
    (labels, source): (&BTreeMap<String, String>, Option<&str>),
    within: Duration,
) -> bool {
    let own = File::open(transcript(state, id)).ok();
    let held = |f: &File| matches!(f.try_lock(), Err(TryLockError::WouldBlock));
    if !clock::poll(within, || !own.as_ref().is_some_and(held)) {
        return false;
    }
    let differs = |r: &SessionRecord| (&r.labels, r.source.as_deref()) != (labels, source);
    if let Some(mut record) = read(state, id).filter(differs) {
        (record.labels, record.source) = (labels.clone(), source.map(str::to_owned));
        write(state, &record).ok();
    }
    true
}

pub(crate) fn remove(state: &Path, id: &str) {
    for ext in ["json", "jsonl"] {
        fs::remove_file(file(state, id, ext)).ok();
    }
}

pub(crate) fn prune(state: &Path, now: u64, keep: u64, live: &BTreeSet<String>) {
    let old = |r: &SessionRecord| now.saturating_sub(r.updated) >= keep && !live.contains(&r.id);
    for record in list(state).unwrap_or_default().iter().filter(|r| old(r)) {
        remove(state, &record.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_past_the_configured_keep_is_pruned_and_one_inside_it_stays() {
        let root = crate::temp_dir("sessions-keep");
        let (state, config) = (root.join("state.json"), root.join("config.toml"));
        fs::write(&config, "[sessions]\nkeep_days = 7\n").unwrap();
        assert_eq!(crate::config::usage_keep_days(&config), 90);
        fs::write(
            &config,
            "[sessions]\nkeep_days = 7\n[usage]\nkeep_days = 400\n",
        )
        .unwrap();
        assert_eq!(crate::config::usage_keep_days(&config), 400);
        let keep = crate::config::sessions_keep(&config);
        assert_eq!(keep, 7 * 86_400);
        let now = 1_800_000_000;
        for (id, days) in [("old", 8), ("young", 6)] {
            let updated = now - days * 86_400;
            let record = SessionRecord {
                id: id.into(),
                updated,
                ..SessionRecord::default()
            };
            write(&state, &record).unwrap();
        }
        prune(&state, now, keep, &BTreeSet::new());
        let left: Vec<String> = list(&state).unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(left, ["young"]);
    }

    #[test]
    fn a_record_written_before_labels_and_source_loads_with_neither() {
        let root = crate::temp_dir("sessions-old");
        let state = root.join("state.json");
        let old = r#"{"id":"s1","agent":"fake","cwd":"/w","title":"hi","updated":5,"turns":1}"#;
        create(&file(&state, "s1", "json"), false)
            .and_then(|mut f| f.write_all(old.as_bytes()))
            .unwrap();
        let all = find(&state, &SessionsLsParams::default()).unwrap();
        let record = all.first().unwrap();
        assert_eq!((record.id.as_str(), record.turns), ("s1", 1));
        assert!(record.labels.is_empty());
        assert_eq!(record.source, None);
        let labelled = SessionsLsParams {
            labels: [("issue".into(), "7".into())].into(),
            ..SessionsLsParams::default()
        };
        assert!(find(&state, &labelled).unwrap().is_empty());
    }

    #[test]
    fn an_id_with_a_slash_or_dots_stays_in_the_folder() {
        let state = Path::new("/srv/shed/state.json");
        let folder = Path::new("/srv/shed/sessions");
        for (id, name) in [
            ("../../etc/passwd", "..%2F..%2Fetc%2Fpasswd.jsonl"),
            ("..", "...jsonl"),
            ("a/b", "a%2Fb.jsonl"),
            ("50%", "50%25.jsonl"),
            ("sess_1.x-2", "sess_1.x-2.jsonl"),
        ] {
            let path = transcript(state, id);
            assert_eq!(path.parent(), Some(folder), "{id}");
            assert_eq!(
                path.file_name().and_then(|n| n.to_str()),
                Some(name),
                "{id}"
            );
        }
    }
}
