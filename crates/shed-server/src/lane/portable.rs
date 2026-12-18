use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

use shed_proto::{ErrorCode, EventKind, RpcError, RunParams};

use super::sessions;

const TAIL: u64 = 512 * 1024;
const BUDGET: usize = 16 * 1024;

fn bad(message: &str) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, message)
}

pub(crate) fn prepare(
    state: &Path,
    run: &mut RunParams,
    redacted: bool,
) -> Result<Option<String>, RpcError> {
    let Some(id) = &run.portable_from else {
        return Ok(None);
    };
    if redacted
        || id.trim().is_empty()
        || id.len() > 255
        || run.acp.is_none()
        || run.machine.is_some()
        || run.resume.is_some()
        || run.fork.is_some()
        || run.replace
        || run.warm
    {
        return Err(bad(
            "portable_from needs a fresh local agent without resume, fork, replace or warm",
        ));
    }
    let missing = || bad("no readable portable history in this workspace");
    let record = sessions::read(state, id).ok_or_else(missing)?;
    if record.id != *id
        || !run.cwd.is_absolute()
        || record.cwd.canonicalize().map_err(|_| missing())?
            != run.cwd.canonicalize().map_err(|_| missing())?
    {
        return Err(missing());
    }
    let mut file = File::open(sessions::transcript(state, id)).map_err(|_| missing())?;
    let len = file.metadata().map_err(|_| missing())?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL)))
        .map_err(|_| missing())?;
    let mut bytes = Vec::new();
    file.take(TAIL)
        .read_to_end(&mut bytes)
        .map_err(|_| missing())?;
    let history = collect(&bytes, len > TAIL).ok_or_else(missing)?;
    run.labels.insert("lineage.kind".into(), "handoff".into());
    run.labels.insert("lineage.parent".into(), id.clone());
    run.labels.insert("lineage.agent".into(), record.agent);
    run.labels.insert("lineage.version".into(), "1".into());
    Ok(Some(history))
}

fn collect(bytes: &[u8], clipped: bool) -> Option<String> {
    let mut turns = Vec::new();
    let mut prompt = None;
    for line in bytes
        .split(|b| *b == b'\n')
        .skip(usize::from(clipped))
        .filter(|l| !l.is_empty())
    {
        match serde_json::from_slice::<EventKind>(line).ok()? {
            EventKind::Turn { prompt: text, .. } => prompt = Some(text),
            EventKind::Reply { text, stop_reason } => {
                if let Some(user) = prompt.take()
                    && stop_reason == "end_turn"
                    && !text.trim().is_empty()
                {
                    turns.push(serde_json::json!({"user":user,"assistant":text}).to_string());
                }
            }
            _ => {}
        }
    }
    let mut used = 2;
    let mut recent = Vec::new();
    for turn in turns.into_iter().rev().take(8) {
        used += turn.len() + 1;
        if used > BUDGET {
            break;
        }
        recent.push(turn);
    }
    recent.reverse();
    (!recent.is_empty()).then(|| format!("[{}]", recent.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recent_complete_text_pairs_fit() {
        let mut lines = String::new();
        for n in 0..10 {
            use std::fmt::Write as _;
            write!(
                lines,
                r#"{{"event":"turn","prompt":"u{n}"}}
{{"event":"reply","text":"a{n}","stop_reason":"end_turn"}}
"#
            )
            .expect("write fixture");
        }
        lines.push_str(
            r#"{"event":"turn","prompt":"incomplete"}
{"event":"reply","text":"ignored","stop_reason":"cancelled"}
{"event":"turn","prompt":"pending"}"#,
        );
        let history = collect(lines.as_bytes(), false).expect("portable fixture");
        assert!(history.contains("u2") && history.contains("a9"));
        assert!(
            !history.contains("u1") && !history.contains("ignored") && !history.contains("pending")
        );
        assert!(collect(lines.replace("a9", &"ก".repeat(BUDGET)).as_bytes(), false).is_none());
        assert!(collect(b"bad record", false).is_none());
    }

    #[test]
    fn reject_missing_or_foreign_workspace_and_native_options() {
        let mut run = RunParams {
            portable_from: Some("source".into()),
            acp: Some("fake".into()),
            cwd: Path::new("/").into(),
            ..RunParams::default()
        };
        let state = crate::temp_dir("portable-history").join("state");
        assert!(prepare(&state, &mut run, false).is_err());
        let record = shed_proto::SessionRecord {
            id: "source".into(),
            cwd: std::env::temp_dir(),
            ..Default::default()
        };
        sessions::write(&state, &record).expect("portable fixture");
        std::fs::write(sessions::transcript(&state,"source"),b"{\"event\":\"turn\",\"prompt\":\"hello\"}\n{\"event\":\"reply\",\"text\":\"answer\",\"stop_reason\":\"end_turn\"}\n").expect("portable fixture");
        assert!(prepare(&state, &mut run, false).is_err());
        run.cwd = record.cwd;
        assert!(prepare(&state, &mut run, true).is_err());
        assert!(prepare(&state, &mut run, false).is_ok());
        run.resume = Some("old".into());
        assert!(prepare(&state, &mut run, false).is_err());
        std::fs::remove_dir_all(state.parent().expect("portable fixture"))
            .expect("portable fixture");
    }
}
