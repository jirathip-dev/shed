use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use super::{var, var_os};

#[derive(Deserialize)]
struct File {
    cloud: Option<CloudConfig>,
}

/// `[cloud]` section of shed's `config.toml` (off by default).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CloudConfig {
    pub enabled: bool,
    pub provider: String,
    pub size: String,
    pub ttl_mins: u64,
    pub max_machines: usize,
    pub fallback_local: bool,
    pub host_name: Option<String>,
    pub bin: Option<PathBuf>,
    pub api_key: Option<String>,
    /// The git repositories of this host, by path, that a VM may get copies of.
    pub shared_repos: Vec<PathBuf>,
    /// The script to run on each new VM of a repository before its agent starts.
    pub setup: Vec<shed_cloud::Setup>,
}

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: shed_cloud::DEFAULT_PROVIDER.to_owned(),
            size: "default".to_owned(),
            ttl_mins: 120,
            max_machines: 2,
            fallback_local: true,
            host_name: None,
            bin: None,
            api_key: None,
            shared_repos: Vec::new(),
            setup: Vec::new(),
        }
    }
}

impl CloudConfig {
    /// Converts this config into `shed_cloud::Limits`.
    #[must_use]
    pub fn limits(&self) -> shed_cloud::Limits {
        shed_cloud::Limits {
            size: self.size.clone(),
            ttl: Duration::from_mins(self.ttl_mins),
            max_machines: self.max_machines,
        }
    }

    /// Display name used when a cloud-requested lane falls back to running on the host.
    #[must_use]
    pub fn host_display_name(&self) -> String {
        if let Some(name) = self.host_name.as_deref().filter(|s| !s.is_empty()) {
            return name.to_owned();
        }
        if let Some(name) = var("SHED_HOST_NAME").filter(|s| !s.is_empty()) {
            return name;
        }
        if let Some(name) = var("HOSTNAME").filter(|s| !s.is_empty()) {
            return name;
        }
        "host".to_owned()
    }

    /// Resolves the provider binary path (explicit config, `$SHED_CLOUD_BIN`, or provider name).
    #[must_use]
    pub fn provider_bin(&self) -> PathBuf {
        self.bin
            .clone()
            .or_else(|| var_os("SHED_CLOUD_BIN").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from(&self.provider))
    }

    /// Resolves optional provider API key (config or `$SHED_CLOUD_API_KEY`).
    #[must_use]
    pub fn provider_api_key(&self) -> Option<String> {
        self.api_key
            .clone()
            .or_else(|| var("SHED_CLOUD_API_KEY").filter(|s| !s.is_empty()))
    }
}

/// Reads `[cloud]` from `config` (missing file or table returns defaults with `enabled = false`).
pub fn cloud(config: &Path) -> Result<CloudConfig, String> {
    let at = config.display();
    let text = match std::fs::read_to_string(config) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        read => read.map_err(|e| format!("{at}: {e}"))?,
    };
    let file = toml::from_str::<File>(&text).map_err(|e| format!("{at}: {e}"))?;
    let cfg = file.cloud.unwrap_or_default();
    if cfg.enabled {
        if !shed_cloud::is_supported_provider(&cfg.provider) {
            return Err(format!(
                "{at}: [cloud] provider = {:?}: unsupported cloud provider",
                cfg.provider
            ));
        }
        if cfg.ttl_mins == 0 || cfg.max_machines == 0 {
            return Err(format!(
                "{at}: [cloud] ttl_mins and max_machines must be positive"
            ));
        }
        if let Some(path) = cfg.shared_repos.iter().find(|p| !p.is_absolute()) {
            return Err(format!(
                "{at}: [cloud] shared_repos: {} is not an absolute path",
                path.display()
            ));
        }
        check_setup(&cfg).map_err(|e| format!("{at}: [[cloud.setup]] {e}"))?;
    }
    Ok(cfg)
}

fn check_setup(cfg: &CloudConfig) -> Result<(), String> {
    for setup in &cfg.setup {
        let mut paths = [&setup.repo, &setup.script].into_iter();
        if let Some(path) = paths.find(|p| !p.is_absolute()) {
            return Err(format!("{} is not an absolute path", path.display()));
        }
        if !(1..cfg.ttl_mins.saturating_mul(60)).contains(&setup.timeout_secs) {
            return Err("timeout_secs must be positive and less than ttl_mins".to_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{CloudConfig, check_setup};

    #[test]
    fn a_setup_names_absolute_paths_and_ends_before_the_ttl() {
        let check = |ttl: u64, entry: &str| {
            let text = format!("ttl_mins = {ttl}\n[[setup]]\n{entry}");
            let cfg = toml::from_str::<CloudConfig>(&text).map_err(|e| e.to_string())?;
            check_setup(&cfg).map(|()| cfg.setup[0].timeout_secs)
        };
        let paths = "repo = \"/r.git\"\nscript = \"/s.sh\"\n";
        assert_eq!(check(120, paths), Ok(600));
        assert_eq!(check(120, &format!("{paths}timeout_secs = 7199")), Ok(7199));
        let relative = paths.replace("/s.sh", "s.sh");
        let long = format!("{paths}timeout_secs = 7200");
        for (ttl, entry, why) in [
            (120, relative.as_str(), "s.sh is not an absolute path"),
            (120, &format!("{paths}timeout_secs = 0"), "must be positive"),
            (120, &long, "less than ttl_mins"),
            (10, paths, "less than ttl_mins"),
            (120, "repo = \"/r.git\"", "missing field `script`"),
            (120, &format!("{paths}branch = \"x\""), "unknown field"),
        ] {
            let said = check(ttl, entry).expect_err(entry);
            assert!(said.contains(why), "{entry}: {said}");
        }
    }
}
