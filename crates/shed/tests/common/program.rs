use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::{fs, process};

/// Puts the program `text` at `path`: a link to one kept copy, since macOS takes 0.3 s to check each new program.
pub fn program(path: &Path, text: &str) {
    fs::remove_file(path).ok();
    if text.contains(&*std::env::temp_dir().to_string_lossy()) {
        return write(path, text);
    }
    let kept = kept(text);
    if fs::hard_link(&kept, path).is_err() {
        fs::copy(&kept, path).expect("the program's copy");
    }
}

fn kept(text: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("programs");
    let at = folder.join(format!("{:016x}", hash.finish()));
    if fs::read_to_string(&at).is_ok_and(|kept| kept == text) {
        return at;
    }
    fs::create_dir_all(&folder).expect("the kept programs");
    let new = format!("{}-{}.new", process::id(), NEXT.fetch_add(1, Relaxed));
    let new = folder.join(new);
    write(&new, text);
    fs::rename(new, &at).expect("the kept program");
    at
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).expect("the program");
    fs::set_permissions(path, fs::Permissions::from_mode(0o555)).expect("chmod");
}
