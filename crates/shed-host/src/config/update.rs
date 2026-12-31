use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::{var, var_os};
use crate::files::found;

#[derive(Deserialize)]
struct File {
    update: Option<Update>,
}

/// `[update]` of shed's config file: where and whether `shed self-update` updates.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Update {
    /// The releases feed: a GitHub repo's `https://github.com/<owner>/<repo>/releases`, a GitLab project's `<project>/-/releases`, or an http(s) or `file://` folder of `v<semver>` folders.
    pub source: String,
    /// `false`: every pass is a no-op and `shed install` writes no update job.
    pub enabled: bool,
    /// The newest version the channel may take.
    pub pin: Option<String>,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            source: "https://github.com/jirathip-dev/shed/releases".to_owned(),
            enabled: true,
            pin: None,
        }
    }
}

pub(super) fn read<File: DeserializeOwned>(config: &Path) -> Result<File, String> {
    let at = config.display();
    let text = found(std::fs::read_to_string(config)).map_err(|e| format!("{at}: {e}"))?;
    toml::from_str(&text.unwrap_or_default()).map_err(|e| format!("{at}: {e}"))
}

/// `[update]` of `config` (missing: the defaults), its source overridden by `$SHED_UPDATE_RELEASES`.
pub fn update(config: &Path) -> Result<Update, String> {
    let at = config.display();
    let mut update = read::<File>(config)?.update.unwrap_or_default();
    if let Some(source) = var("SHED_UPDATE_RELEASES") {
        update.source = source;
    }
    let schemes = ["http://", "https://", "file://"];
    if !schemes.iter().any(|s| update.source.starts_with(s)) {
        let source = &update.source;
        return Err(format!(
            "{at}: [update] source = {source:?}: not http(s) or file://"
        ));
    }
    Ok(update)
}

/// `$SHED_UPDATE_SIGNERS`: an allowed-signers file used in place of the release key built in.
#[must_use]
pub fn update_signers() -> Option<PathBuf> {
    var_os("SHED_UPDATE_SIGNERS").map(PathBuf::from)
}

/// The crates.io sparse index a release's `shed-client` must be on: `$SHED_UPDATE_CRATES`, else `https://index.crates.io`.
#[must_use]
pub fn update_crates() -> String {
    var("SHED_UPDATE_CRATES").unwrap_or_else(|| "https://index.crates.io".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_source_is_github_and_an_explicit_one_is_never_rewritten() {
        let config = crate::temp_dir("update-source").join("config.toml");
        let source = || update(&config).unwrap().source;
        assert_eq!(source(), "https://github.com/jirathip-dev/shed/releases");
        let gitlab = "https://gitlab.com/guyjrt/shed/-/releases";
        std::fs::write(&config, format!("[update]\nsource = \"{gitlab}\"\n")).unwrap();
        assert_eq!(source(), gitlab);
    }
}
