use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use crate::screen::{Screen, Size};

/// Scrollback lines each terminal keeps by default.
pub const LINES: usize = 5_000;
/// Scrollback bytes each terminal keeps by default.
pub const BYTES: usize = 8 << 20;

const COPY_BUF: usize = 256 << 10;

/// How much history a terminal keeps, and where its output log goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    /// Scrollback lines kept.
    pub lines: usize,
    /// Scrollback bytes kept, and the most of the log read back on restore.
    pub bytes: usize,
    pub log: Option<PathBuf>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            lines: LINES,
            bytes: BYTES,
            log: None,
        }
    }
}

impl History {
    fn max(&self) -> u64 {
        u64::try_from(self.bytes).unwrap_or(u64::MAX)
    }

    pub fn restore(&self, size: Size, repaint: Option<&str>) -> io::Result<Screen> {
        let mut screen = Screen::bounded(size, self.lines, self.bytes);
        let file = self.log.as_ref().map(File::open);
        match file {
            Some(Ok(file)) => {
                screen.feed(&tail(file, self.max())?);
                screen.feed(repaint.map_or(b"\x1b[?1049l\r\n".as_slice(), str::as_bytes));
            }
            Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => screen.feed(repaint.unwrap_or_default().as_bytes()),
        }
        screen.take_replies();
        screen.take_reports();
        Ok(screen)
    }
}

pub fn tail(mut r: impl Read + Seek, max: u64) -> io::Result<Vec<u8>> {
    let len = r.seek(SeekFrom::End(0))?;
    let cap = usize::try_from(len.min(max)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(cap);
    copy_tail_at(r, len, max, &mut bytes)?;
    Ok(bytes)
}

fn copy_tail(mut r: impl Read + Seek, max: u64, out: &mut impl Write) -> io::Result<u64> {
    let len = r.seek(SeekFrom::End(0))?;
    copy_tail_at(r, len, max, out)
}

fn copy_tail_at(
    mut r: impl Read + Seek,
    len: u64,
    max: u64,
    out: &mut impl Write,
) -> io::Result<u64> {
    let cut = len.saturating_sub(max);
    r.seek(SeekFrom::Start(cut))?;
    let mut r = r.take(max);
    let mut head = [0u8; 3];
    let mut head_len = 0usize;
    while head_len < head.len() {
        let Some(slot) = head.get_mut(head_len..) else {
            break;
        };
        let n = r.read(slot)?;
        if n == 0 {
            break;
        }
        head_len += n;
    }
    let head_keep = whole(head.get(..head_len).unwrap_or_default(), cut);
    out.write_all(head_keep)?;
    Ok(u64::try_from(head_keep.len()).unwrap_or(u64::MAX) + io::copy(&mut r, out)?)
}

fn whole(head: &[u8], cut: u64) -> &[u8] {
    let partial = head
        .iter()
        .take_while(|b| cut > 0 && *b & 0xc0 == 0x80)
        .count();
    head.get(partial..).unwrap_or_default()
}

pub(crate) struct Log {
    file: File,
    path: PathBuf,
    len: u64,
    max: u64,
}

fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
}

impl Log {
    pub(crate) fn open(history: &History) -> io::Result<Option<Self>> {
        let Some(path) = &history.log else {
            return Ok(None);
        };
        if let Some(dir) = path.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
        let file = create(path)?;
        Ok(Some(Self {
            len: file.metadata()?.len(),
            file,
            path: path.clone(),
            max: history.max(),
        }))
    }

    pub(crate) fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.len += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if self.len > self.max.saturating_mul(2) {
            let tmp = self.path.with_extension("log.tmp");
            fs::remove_file(&tmp).ok();
            let src = BufReader::with_capacity(COPY_BUF, File::open(&self.path)?);
            let mut dst = BufWriter::with_capacity(COPY_BUF, create(&tmp)?);
            self.len = copy_tail(src, self.max, &mut dst)?;
            dst.flush()?;
            drop(dst);
            fs::rename(&tmp, &self.path)?;
            self.file = create(&self.path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counting<R>(R, u64);

    impl<R: Read> Read for Counting<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            self.1 += u64::try_from(n).unwrap();
            Ok(n)
        }
    }

    impl<R: Seek> Seek for Counting<R> {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.0.seek(pos)
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("shed-history-{}-{name}", crate::runner::pid()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn tail_reads_only_the_tail_and_skips_a_cut_character() {
        let dir = temp("tail");
        let path = dir.join("t.log");
        let mut old = vec![b'x'; 64 << 20];
        old.extend("é".as_bytes());
        old.extend(vec![b'y'; BYTES - 1]);
        fs::write(&path, &old).expect("write");
        let mut file = Counting(File::open(&path).expect("open"), 0);
        let bytes = tail(&mut file, u64::try_from(BYTES).unwrap()).expect("tail");
        assert_eq!(
            file.1,
            u64::try_from(BYTES).unwrap(),
            "reads exactly the 8 MiB tail"
        );
        assert_eq!(bytes, vec![b'y'; BYTES - 1]);
        let whole = tail(io::Cursor::new("é".as_bytes()), 8).expect("tail");
        assert_eq!(whole, "é".as_bytes(), "nothing is skipped without a cut");
        fs::remove_dir_all(dir).expect("clean");
    }

    #[test]
    fn the_log_stays_under_twice_the_cap_and_restores_the_tail() {
        let dir = temp("log");
        let history = History {
            lines: 3,
            bytes: 64,
            log: Some(dir.join("sub").join("t.log")),
        };
        let mut log = Log::open(&history).expect("open").expect("log");
        for i in 0..100 {
            log.append(format!("line{i}\r\n").as_bytes())
                .expect("append");
            assert!(log.len <= 128 && log.len == fs::metadata(&log.path).expect("meta").len());
        }
        let size = Size { rows: 2, cols: 20 };
        let screen = history.restore(size, None).expect("restore");
        assert_eq!(screen.history(100), "line97\nline98\nline99");
        let none = History::default().restore(size, None).expect("no log");
        assert_eq!(none.history(100), "");
        fs::remove_dir_all(dir).expect("clean");
    }
}

#[cfg(kani)]
mod laws {
    use super::*;

    #[kani::proof]
    #[kani::unwind(5)]
    fn a_cut_tail_starts_on_a_whole_character() {
        let bytes: [u8; 3] = kani::any();
        let len: usize = kani::any_where(|l| *l <= 3);
        let cut: u64 = kani::any();
        let head = &bytes[..len];
        let kept = whole(head, cut);
        let dropped = len - kept.len();
        assert!(head.ends_with(kept));
        assert!(head[..dropped].iter().all(|b| b & 0xc0 == 0x80));
        if cut == 0 {
            assert_eq!(kept, head);
        } else {
            assert!(kept.first().is_none_or(|b| b & 0xc0 != 0x80));
        }
    }
}
