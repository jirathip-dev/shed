use std::fmt::Write as _;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use sha2::{Digest as _, Sha256};
use shed_core::runner::ExitStatus;
use shed_proto::{Account, CredentialsRecord, Drift, ErrorCode, Provider, RpcError};

use super::{LIMIT, exec};
use crate::store::Store;

const KEYCHAIN: Duration = Duration::from_secs(10);

fn service(record: &CredentialsRecord, folder: Option<&Path>) -> String {
    let Some(folder) = folder else {
        return record.service.clone();
    };
    let sum = Sha256::digest(folder.to_string_lossy().as_bytes());
    let hex = sum.iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").ok();
        hex
    });
    let short: String = hex.chars().take(record.folder_hash).collect();
    format!("{}-{short}", record.service)
}

pub(crate) async fn keychain(
    record: &CredentialsRecord,
    folder: Option<&Path>,
    limit: u64,
) -> io::Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
    let service = service(record, folder);
    let cmd: Vec<String> = (record.keychain.iter())
        .map(|a| a.replace("{service}", &service))
        .collect();
    exec(&cmd, Vec::new(), KEYCHAIN, limit).await
}

fn file(record: &CredentialsRecord, folder: Option<&Path>, home: &Path) -> PathBuf {
    let dir = folder.map_or_else(|| home.join(&record.default_dir), Path::to_path_buf);
    dir.join(&record.file)
}

/// When the account's credentials file was last written, in unix milliseconds, 0 without a file; none without a record.
#[must_use]
pub fn file_at(provider: &Provider, folder: Option<&Path>, home: &Path) -> Option<u64> {
    let file = file(provider.credentials.as_ref()?, folder, home);
    let written = std::fs::metadata(file).and_then(|m| m.modified()).ok();
    let since = written.and_then(|w| w.duration_since(UNIX_EPOCH).ok());
    Some(since.map_or(0, |s| u64::try_from(s.as_millis()).unwrap_or(u64::MAX)))
}

/// Refuses an account whose login, begun when the file was from `before`, wrote the file and left another keychain item.
pub fn landed(
    provider: &Provider,
    account: &Account,
    home: &Path,
    before: u64,
) -> Result<(), RpcError> {
    let folder = account.folder.as_deref();
    let wrote = file_at(provider, folder, home).is_some_and(|t| t != before);
    let Some(record) =
        (provider.credentials.as_ref()).filter(|_| wrote && account.drift == Some(Drift::Drifted))
    else {
        return Ok(());
    };
    let why = format!(
        "login wrote {} but the keychain item still differs: the keychain is not writable from shed serve's \
         session; {}",
        record.file,
        fix(provider, record, folder)
    );
    Err(RpcError::new(ErrorCode::AccountSignedOut, why))
}

pub(crate) fn fix(
    provider: &Provider,
    record: &CredentialsRecord,
    folder: Option<&Path>,
) -> String {
    let login = provider.login.as_deref().unwrap_or_default();
    let set = match (&provider.config_dir_var, folder) {
        (Some(var), Some(f)) => format!("{var}='{}' ", f.display()),
        _ => String::new(),
    };
    format!(
        "keychain and {} disagree: run {set}{login} in a Terminal on this Mac's desktop session",
        record.file
    )
}

pub(super) async fn compare(
    record: &CredentialsRecord,
    folder: Option<&Path>,
    home: &Path,
) -> Drift {
    let file = file(record, folder, home);
    let Ok(file) = std::fs::read(file).map(|b| Sha256::digest(b.trim_ascii_end())) else {
        return Drift::Clear;
    };
    match keychain(record, folder, LIMIT).await {
        Ok((status, out, _)) if status.success() => {
            if Sha256::digest(out.trim_ascii_end()) == file {
                Drift::Clear
            } else {
                Drift::Drifted
            }
        }
        Ok((status, ..)) if status.code() == Some(record.missing) => Drift::Clear,
        Err(e) if e.kind() == ErrorKind::NotFound => Drift::Clear,
        _ => Drift::Unknown,
    }
}

pub async fn drift(
    store: &Store,
    provider: &Provider,
    name: &str,
    home: &Path,
) -> Result<Option<Drift>, RpcError> {
    let began = store.began(provider, name)?;
    let Some(record) = &provider.credentials else {
        return Ok(None);
    };
    let drift = compare(record, began.folder.as_deref(), home).await;
    store.learned(provider, name, &began, |r| r.drifted(drift, &began))?;
    Ok(Some(drift))
}

#[cfg(test)]
mod tests {
    use shed_proto::CredentialsRecord;

    use super::service;

    #[test]
    fn a_named_folders_service_ends_in_its_paths_sha256() {
        let record = CredentialsRecord {
            file: ".credentials.json".into(),
            default_dir: ".fake".into(),
            service: "Fake-credentials".into(),
            folder_hash: 8,
            keychain: Vec::new(),
            missing: 44,
        };
        assert_eq!(service(&record, None), "Fake-credentials");
        let named = service(&record, Some("/a/work".as_ref()));
        assert_eq!(named, "Fake-credentials-769c685e");
    }
}
