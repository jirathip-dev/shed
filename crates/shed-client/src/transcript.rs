use shed_proto::{EventKind, Logged, SteerOutcome};

/// A search whose query has no visible text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("search query is blank")]
pub struct BlankQuery;

/// Up to `limit` prompt, steered message and top-level reply sequence numbers matching `query`, newest first.
pub fn search(events: &[Logged], query: &str, limit: usize) -> Result<Vec<u64>, BlankQuery> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err(BlankQuery);
    }
    let mut hits = Vec::new();
    let mut remaining = events;
    while !remaining.is_empty() && hits.len() < limit {
        let start = remaining
            .iter()
            .rposition(|e| matches!(e.kind, EventKind::Turn { .. }))
            .unwrap_or(0);
        let (earlier, turn) = remaining.split_at(start);
        remaining = earlier;
        let joined = turn.iter().filter(|e| steer_match(e, &needle));
        let joined = joined.map(|e| e.seq);
        let mut found: Vec<u64> = joined.chain(reply_match(turn, &needle)).collect();
        if let Some(Logged {
            seq,
            kind: EventKind::Turn { prompt, .. },
        }) = turn.first()
            && prompt.to_lowercase().contains(&needle)
        {
            found.push(*seq);
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        hits.extend(found);
    }
    hits.truncate(limit);
    Ok(hits)
}

fn steer_match(event: &Logged, needle: &str) -> bool {
    matches!(&event.kind, EventKind::Steer { prompt, outcome: SteerOutcome::Joined, .. }
        if prompt.to_lowercase().contains(needle))
}

fn reply_match(turn: &[Logged], needle: &str) -> Option<u64> {
    let mut chunks = String::new();
    let mut first = None;
    for event in turn {
        match &event.kind {
            EventKind::Reply { text, .. } if !text.is_empty() => {
                return text.to_lowercase().contains(needle).then_some(event.seq);
            }
            EventKind::Text {
                text,
                parent_call: None,
            } if !text.is_empty() => {
                first.get_or_insert(event.seq);
                chunks.push_str(text);
            }
            _ => {}
        }
    }
    first.filter(|_| chunks.to_lowercase().contains(needle))
}
