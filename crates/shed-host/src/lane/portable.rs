use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

use shed_proto::{ErrorCode, EventKind, RpcError, RunParams, SteerOutcome};

use super::sessions;

const TAIL: u64 = 512 * 1024;
const BUDGET: usize = 16 * 1024;

fn bad(message: &str) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, message)
}

pub fn prepare(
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
        let Ok(kind) = serde_json::from_slice::<EventKind>(line) else {
            prompt = None;
            continue;
        };
        match kind {
            EventKind::Turn { prompt: text, .. } => prompt = Some(text),
            EventKind::Steer {
                prompt: text,
                outcome: SteerOutcome::Joined,
                ..
            } => {
                if let Some(prompt) = &mut prompt {
                    prompt.push_str("\n\n");
                    prompt.push_str(&text);
                }
            }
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
    fn a_message_that_joined_a_turn_is_part_of_its_prompt() {
        let lines = [
            r#"{"event":"turn","prompt":"fix it"}"#,
            r#"{"event":"steer","prompt":"and test","outcome":"joined"}"#,
            r#"{"event":"steer","prompt":"lost","outcome":"failed","reason":"busy"}"#,
            r#"{"event":"reply","text":"done","stop_reason":"end_turn"}"#,
        ];
        let history = collect(lines.join("\n").as_bytes(), false).unwrap();
        let history: serde_json::Value = serde_json::from_str(&history).unwrap();
        let want = serde_json::json!([{"user": "fix it\n\nand test", "assistant": "done"}]);
        assert_eq!(history, want);
    }

    #[test]
    fn bug_847_a_corrupt_record_drops_only_its_own_pair() {
        let ask = |n| format!(r#"{{"event":"turn","prompt":"u{n}"}}"#);
        let reply = |n| format!(r#"{{"event":"reply","text":"a{n}","stop_reason":"end_turn"}}"#);
        let pairs = |bytes: &[u8]| {
            let history = collect(bytes, false).expect("portable fixture");
            let turns: Vec<std::collections::BTreeMap<String, String>> =
                serde_json::from_str(&history).expect("portable fixture");
            let texts = turns
                .iter()
                .map(|t| format!("{}-{}", t["user"], t["assistant"]));
            texts.collect::<Vec<_>>()
        };

        let torn = r#"{"event":"rep"#.to_owned();
        let lost_reply = [ask(1), reply(1), ask(2), torn.clone(), ask(3), reply(3)];
        assert_eq!(pairs(lost_reply.join("\n").as_bytes()), ["u1-a1", "u3-a3"]);
        let lost_turn = [ask(1), reply(1), torn.clone(), reply(2), ask(3), reply(3)];
        assert_eq!(pairs(lost_turn.join("\n").as_bytes()), ["u1-a1", "u3-a3"]);
        let merged = format!("{torn}{}", ask(2));
        let mismatched = [ask(1), merged, reply(2), ask(3), reply(3)];
        assert_eq!(pairs(mismatched.join("\n").as_bytes()), ["u3-a3"]);

        let mut invalid = [ask(1), reply(1)].join("\n").into_bytes();
        invalid.extend_from_slice(b"\n\xff\xfe\n");
        invalid.extend_from_slice([ask(3), reply(3)].join("\n").as_bytes());
        assert_eq!(pairs(&invalid), ["u1-a1", "u3-a3"]);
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
