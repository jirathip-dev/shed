mod balance;
mod day;
mod drift;
mod limit;
mod status;
mod usage;

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::Duration;

use shed_core::runner::{self, ExitStatus};
use shed_proto::Provider;

pub(crate) use balance::fell;
pub(crate) use day::month_of;
pub use day::{month, today};
pub use drift::{drift, file_at, landed};
pub(crate) use drift::{fix, keychain};
pub use limit::limit;
pub use status::{stale, status};
pub(crate) use usage::with_why;
pub use usage::{merge_quota, merge_usage};

const TIMEOUT: Duration = Duration::from_mins(2);
const LIMIT: u64 = 1 << 16;

/// The argv that runs `line` for an account in `folder` (none: the CLI's default) with `env` set and `unset` unset.
#[must_use]
pub fn command(
    provider: &Provider,
    folder: Option<&Path>,
    line: &str,
    env: &BTreeMap<String, String>,
    unset: &[String],
) -> Vec<String> {
    let var = provider.config_dir_var.iter().filter(|_| folder.is_none());
    let gone = crate::env::dropped(provider).chain(unset).chain(var);
    let mut cmd = vec!["env".to_owned()];
    cmd.extend(gone.flat_map(|v| ["-u".to_owned(), v.clone()]));
    if let (Some(var), Some(folder)) = (&provider.config_dir_var, folder) {
        cmd.push(format!("{var}={}", folder.display()));
    }
    let set = provider.env.iter().chain(env);
    cmd.extend(set.map(|(k, v)| format!("{k}={v}")));
    cmd.extend(["sh".to_owned(), "-c".to_owned(), line.to_owned()]);
    cmd
}

async fn exec(
    cmd: &[String],
    input: Vec<u8>,
    timeout: Duration,
    limit: u64,
) -> io::Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
    let env = BTreeMap::new();
    runner::exec(cmd, Path::new("/"), &env, input, timeout, limit).await
}

async fn run(cmd: &[String]) -> Result<(bool, String, String), String> {
    let ran = exec(cmd, Vec::new(), TIMEOUT, LIMIT).await;
    let (status, out, err) = ran.map_err(|e| e.to_string())?;
    Ok((
        status.success(),
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    ))
}

pub async fn logout(provider: &Provider, folder: Option<&Path>) {
    if let Some(line) = &provider.logout {
        let none = BTreeMap::new();
        run(&command(provider, folder, line, &none, &[])).await.ok();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use shed_proto::Cache;

    use super::command;
    use crate::store::tests::provider;

    #[test]
    fn a_command_sets_the_folder_and_inherits_no_scrubbed_variable() {
        let mut p = provider();
        p.scrub = vec!["FAKE_TOKEN".into()];
        p.cache = Some(Cache {
            api_vars: vec!["FAKE_API_KEY".into()],
            plan: 0,
            api: 0,
        });
        let none = BTreeMap::new();
        let named = command(&p, Some("/a/work".as_ref()), "fake auth", &none, &[]);
        let want = "env -u FAKE_TOKEN -u FAKE_API_KEY FAKE_HOME=/a/work sh -c fake auth";
        assert_eq!(named.join(" "), want);
        let default = command(&p, None, "fake auth", &none, &[]);
        let want = "env -u FAKE_TOKEN -u FAKE_API_KEY -u FAKE_HOME sh -c fake auth";
        assert_eq!(default.join(" "), want);
    }
}
