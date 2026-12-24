use std::sync::Arc;
use std::time::Duration;

use shed_core::{Color, Snapshot, Terminal, Wake};
use shed_proto::{self as proto, Line, Run, ScreenUpdate};
use tokio::net::unix::OwnedWriteHalf;

const EVERY: Duration = Duration::from_millis(50);

fn color(c: Option<Color>) -> Option<proto::Color> {
    c.map(|c| match c {
        Color::Index(i) => proto::Color::Index(i),
        Color::Rgb(r, g, b) => proto::Color::Rgb([r, g, b]),
    })
}

fn run(r: &shed_core::Run) -> Run {
    let pen = r.pen;
    Run {
        text: r.text.clone(),
        fg: color(pen.fg),
        bg: color(pen.bg),
        bold: pen.bold,
        italic: pen.italic,
        underline: pen.underline,
        inverse: pen.inverse,
    }
}

fn diff(last: Option<&Snapshot>, now: &Snapshot, seq: u64) -> Option<ScreenUpdate> {
    if last == Some(now) {
        return None;
    }
    let full = last.is_none_or(|l| l.size != now.size);
    let lines = (0..now.size.rows)
        .zip(&now.rows)
        .filter(|&(i, row)| full || last.and_then(|l| l.rows.get(usize::from(i))) != Some(row))
        .map(|(row, runs)| Line {
            row,
            runs: runs.iter().map(run).collect(),
        })
        .collect();
    Some(ScreenUpdate {
        seq,
        full,
        rows: now.size.rows,
        cols: now.size.cols,
        cursor: [now.cursor.0, now.cursor.1],
        scrollback: now.scrollback,
        lines,
    })
}

fn redacted(mut snap: Snapshot, shown: &str) -> Snapshot {
    let texts: Vec<String> = (snap.rows.iter())
        .map(|row| row.iter().map(|r| r.text.as_str()).collect())
        .collect();
    for ((row, text), shown) in snap.rows.iter_mut().zip(&texts).zip(shown.split('\n')) {
        if shown != text.trim_end() {
            *row = vec![shed_core::Run {
                text: shown.to_owned(),
                pen: shed_core::Pen::default(),
            }];
        }
    }
    snap
}

pub struct Watch {
    term: Arc<Terminal>,
    redact: bool,
    since: Option<u64>,
    first: (u64, Snapshot),
}

impl Watch {
    /// A watch of `term` from its screen as it is now, so a change before [`Watch::run`] comes as a diff.
    #[must_use]
    pub fn new(term: Arc<Terminal>, since: Option<u64>, redact: bool) -> Self {
        let first = snapshot(&term, redact);
        Self {
            term,
            redact,
            since,
            first,
        }
    }

    pub async fn run(self, out: &mut OwnedWriteHalf) {
        let (mut seq, mut now) = self.first;
        let mut last = (self.since == Some(seq)).then(|| now.clone());
        let mut exited = false;
        loop {
            if let Some(update) = diff(last.as_ref(), &now, seq) {
                let mut line = serde_json::to_vec(&update).unwrap_or_default();
                line.push(b'\n');
                if !crate::send(out, &line).await {
                    return;
                }
                shed_core::clock::rest(EVERY).await;
            }
            if exited {
                return;
            }
            let changed = self.term.wait_until(|t| t.changes() != seq, None).await;
            exited = !matches!(changed, Ok(Wake::Matched));
            last = Some(now);
            (seq, now) = snapshot(&self.term, self.redact);
        }
    }
}

fn snapshot(term: &Terminal, redact: bool) -> (u64, Snapshot) {
    if !redact {
        return term.snapshot();
    }
    term.with_screen(|s| (term.changes(), redacted(s.snapshot(), &s.redacted_text())))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::{Watch, redacted};
    use shed_core::{Screen, Size, Terminal, clock};
    use tokio::io::{AsyncBufReadExt as _, BufReader};

    #[tokio::test]
    async fn a_change_right_after_a_watch_begins_comes_as_a_diff() {
        let (env, size): ([(&str, &str); 0], _) = ([], Size { rows: 4, cols: 20 });
        let term = Arc::new(Terminal::spawn(&["cat"], Path::new("/"), env, size).unwrap());
        let since = term.changes();
        let watch = Watch::new(Arc::clone(&term), Some(since), false);
        term.write(b"x").unwrap();
        let patience = Some(clock::now() + clock::PATIENCE);
        let echoed = |t: &Terminal| t.changes() != since;
        term.wait_until(echoed, patience).await.unwrap();
        let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
        let mut out = ours.into_split().1;
        let watching = tokio::spawn(async move { watch.run(&mut out).await });
        let mut line = String::new();
        let mut updates = BufReader::new(theirs);
        updates.read_line(&mut line).await.unwrap();
        let update: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(update["full"], false, "{update}");
        assert_eq!(update["lines"][0]["runs"][0]["text"], "x", "{update}");
        watching.abort();
        term.kill(std::time::Duration::ZERO).unwrap();
    }

    #[test]
    fn bug_838_a_watched_screen_hides_a_secret_tail_wrapped_from_scrollback() {
        let mut s = Screen::new(Size { rows: 2, cols: 20 }, 100);
        s.feed(b"https://x/?token=abcdefghijk&x=1\r\n\x1b[1mok   \x1b[m");
        let snap = redacted(s.snapshot(), &s.redacted_text());
        let rows: Vec<String> = snap
            .rows
            .iter()
            .map(|r| r.iter().map(|r| r.text.as_str()).collect())
            .collect();
        assert_eq!(rows, ["&x=1", "ok   "]);
        assert!(snap.rows[1][0].pen.bold);
    }
}
