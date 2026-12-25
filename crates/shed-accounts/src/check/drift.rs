use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use sha2::{Digest as _, Sha256};
use shed_core::runner;
use shed_proto::{CredentialsRecord, Drift, Provider, RpcError};

use super::LIMIT;
use crate::store::{Reading, Store};

const KEYCHAIN: Duration = Duration::from_secs(10);

pub(crate) fn service(record: &CredentialsRecord, folder: Option<&Path>) -> String {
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

pub(super) async fn compare(
    record: &CredentialsRecord,
    folder: Option<&Path>,
    home: &Path,
) -> Drift {
    let dir = folder.map_or_else(|| home.join(&record.default_dir), Path::to_path_buf);
    let Ok(file) =
        std::fs::read(dir.join(&record.file)).map(|b| Sha256::digest(b.trim_ascii_end()))
    else {
        return Drift::Clear;
    };
    let service = service(record, folder);
    let cmd: Vec<String> = (record.keychain.iter())
        .map(|a| a.replace("{service}", &service))
        .collect();
    let env = BTreeMap::new();
    match runner::exec(&cmd, Path::new("/"), &env, Vec::new(), KEYCHAIN, LIMIT).await {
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
    let folder = store.folder(provider, name)?;
    let Some(record) = &provider.credentials else {
        return Ok(None);
    };
    let drift = compare(record, folder.as_deref(), home).await;
    let reading = Reading {
        drift: Some(drift),
        ..store.reading(provider, name)
    };
    store.keep(provider, name, reading)?;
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
