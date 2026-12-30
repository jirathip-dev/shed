use std::fs::{self, File};
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Component, Path, PathBuf};

use shed_proto::{ErrorCode, RpcError, Upload, UploadParams};

use crate::call::{invalid, io_error};

fn folder(state: &Path, name: &str) -> PathBuf {
    state
        .with_file_name("uploads")
        .join(format!("{name}.files"))
}

pub fn remove(state: &Path, name: &str) {
    fs::remove_dir_all(folder(state, name)).ok();
}

pub fn file(state: &Path, name: &str, handle: &str) -> Result<PathBuf, RpcError> {
    let mut parts = Path::new(handle).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    let path = folder(state, name).join(handle);
    if plain && path.is_file() {
        Ok(path)
    } else {
        Err(invalid(format!("{name} has no upload {handle:?}")))
    }
}

fn start(dir: &Path, file: &str) -> Result<(PathBuf, String, File), RpcError> {
    let base = Path::new(file).file_name().unwrap_or_default();
    let base: String = (base.to_string_lossy().chars())
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '.' | '_' | '-' => c,
            _ => '_',
        })
        .collect();
    crate::files::private_dir(dir).map_err(io_error)?;
    for n in 1_u64.. {
        let handle = format!("{n}-{base}");
        let path = dir.join(&handle);
        let mut open = fs::OpenOptions::new();
        match open.write(true).create_new(true).mode(0o600).open(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            opened => return Ok((path, handle, opened.map_err(io_error)?)),
        }
    }
    Err(invalid("no free upload name"))
}

pub fn save(state: &Path, p: UploadParams, cap: u64) -> Result<Upload, RpcError> {
    let (path, handle, mut saved) = match (p.handle, p.file) {
        (Some(handle), _) => {
            let path = file(state, &p.name, &handle)?;
            let opened = fs::OpenOptions::new().append(true).open(&path);
            (path, handle, opened.map_err(io_error)?)
        }
        (None, Some(name)) => start(&folder(state, &p.name), &name)?,
        (None, None) => return Err(invalid("upload needs a file or a handle")),
    };
    let had = saved.metadata().map_err(io_error)?.len();
    if p.offset != had {
        return Err(invalid(format!(
            "{handle}: offset {} but {had} bytes are saved",
            p.offset
        )));
    }
    let size = had.saturating_add(u64::try_from(p.data.len()).unwrap_or(u64::MAX));
    if size > cap {
        fs::remove_file(&path).ok();
        let why = format!("{handle}: {size} bytes, over the upload limit of {cap}");
        return Err(RpcError::new(ErrorCode::Limit, why));
    }
    saved.write_all(&p.data).map_err(io_error)?;
    Ok(Upload { handle, size })
}
