use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::Path;

/// Makes `dir` and each missing folder above it, all with mode 0700; a folder that is there keeps its mode.
pub fn private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// Opens `path` to append or, emptied, to write; a new file has mode 0600, in a [`private_dir`].
pub fn create(path: &Path, append: bool) -> io::Result<File> {
    private_dir(path.parent().unwrap_or(path))?;
    let mut open = fs::OpenOptions::new();
    open.create(true).mode(0o600);
    if append {
        open.append(true).open(path)
    } else {
        open.write(true).truncate(true).open(path)
    }
}

/// Puts `bytes` in place of the JSON file `path` by a rename; the new file's mode is the umask's.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

/// What `read` gave, or `None` when nothing is there.
pub fn found<T>(read: io::Result<T>) -> io::Result<Option<T>> {
    match read {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}
