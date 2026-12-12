use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use shed_proto::BUILD;
use shed_proto::flow::{
    Class, Disagreement, FlowReport, Mode, Report, key::Key, link::Link, machine::Machine,
    terminal::Terminal,
};

const WEEK: u64 = 7 * 86_400;

fn lines_file(state: &Path) -> PathBuf {
    state.with_file_name("flow-shadow.jsonl")
}

fn counts_file(state: &Path) -> PathBuf {
    state.with_file_name("flow-counts.json")
}

fn open(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.create(true).write(true).mode(0o600);
    options.truncate(true).open(path)
}

pub(super) fn counts(state: &Path) -> Vec<FlowReport> {
    let kept = fs::read(counts_file(state)).ok();
    kept.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    open(&tmp)?.write_all(bytes)?;
    fs::rename(&tmp, path)
}

pub(super) fn write(state: &Path, counts: &[FlowReport]) -> io::Result<()> {
    write_atomic(&counts_file(state), &serde_json::to_vec(counts)?)
}

pub(crate) fn report(state: &Path, since: Option<u64>, now: u64) -> Report {
    let since = since.unwrap_or(now.saturating_sub(WEEK));
    let kept = counts(state);
    let mut flows = vec![
        super::fresh::<Terminal>(&kept, Mode::Drive),
        super::fresh::<Link>(&kept, Mode::Drive),
        super::fresh::<Machine>(&kept, Mode::Drive),
        super::account::report(),
        super::fresh::<Key>(&kept, Mode::Drive),
    ];
    let text = fs::read_to_string(lines_file(state)).unwrap_or_default();
    let lines = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Disagreement>(l).ok());
    for d in lines.filter(|d| d.at >= since) {
        let Some(flow) = flows.iter_mut().find(|f| f.flow == d.flow) else {
            continue;
        };
        let same = |c: &&mut Class| {
            (c.kind, &c.row, &c.table, &c.code) == (d.kind, &d.row, &d.table, &d.code)
        };
        match flow.disagreements.iter_mut().find(same) {
            Some(class) => (class.count, class.last) = (class.count + 1, d.at),
            None => flow.disagreements.push(Class {
                kind: d.kind,
                row: d.row,
                table: d.table,
                code: d.code,
                count: 1,
                first: d.at,
                last: d.at,
                sample: d.id,
            }),
        }
    }
    Report {
        build: BUILD.to_owned(),
        since,
        flows,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    #[test]
    fn counts_are_replaced_whole_so_a_reader_of_the_old_file_never_sees_a_torn_one() {
        let state = crate::temp_dir("shadow-atomic").join("state.json");
        let mut one = crate::links::Links::default().flow();
        one.subjects = 1;
        write(&state, std::slice::from_ref(&one)).unwrap();
        let mut old = fs::File::open(counts_file(&state)).unwrap();
        let mut two = one.clone();
        two.subjects = 2;
        write(&state, std::slice::from_ref(&two)).unwrap();
        let mut seen = Vec::new();
        old.read_to_end(&mut seen).unwrap();
        let seen: Vec<FlowReport> = serde_json::from_slice(&seen).unwrap();
        assert_eq!(seen, [one], "the old file was never rewritten in place");
        assert_eq!(counts(&state), [two]);
        assert!(!state.with_file_name("flow-counts.json.tmp").exists());
    }
}
