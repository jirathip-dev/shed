use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use crate::config;

pub(crate) fn discover(agent: &str, env: &mut BTreeMap<String, String>) {
    if env.contains_key("PATH")
        || agent.is_empty()
        || !agent
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return;
    }
    if let Some(path) = config::var("PATH")
        && let Some(expanded) = expanded(&super::home(), &path, agent)
    {
        env.insert("PATH".into(), expanded);
    }
}

fn expanded(home: &Path, path: &str, agent: &str) -> Option<String> {
    let executable = |dir: &Path| {
        dir.join(agent)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if !home.is_absolute()
        || path.is_empty()
        || std::env::split_paths(path).any(|d| d.is_absolute() && executable(&d))
    {
        return None;
    }
    let fixed = [
        ".local/bin",
        ".volta/bin",
        ".bun/bin",
        ".local/share/mise/installs/node/latest/bin",
    ];
    let mut bins = fixed.map(|dir| home.join(dir)).to_vec();
    for root in [
        ".nvm/versions/node",
        ".config/nvm/versions/node",
        ".local/share/mise/installs/node",
    ] {
        let Ok(entries) = home.join(root).read_dir() else {
            continue;
        };
        let mut versions: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let version = name
                    .to_str()?
                    .trim_start_matches('v')
                    .split('.')
                    .map(str::parse::<u32>)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                Some((version, entry.path().join("bin")))
            })
            .collect();
        versions.sort_unstable_by(|a, b| b.cmp(a));
        bins.extend(versions.into_iter().map(|(_, bin)| bin));
    }
    bins.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(std::path::PathBuf::from));
    let bin = bins.iter().find(|d| executable(d))?;
    let suffix = std::env::join_paths([bin]).ok()?.into_string().ok()?;
    Some(format!("{path}:{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn service_discovers_newest_executable_behind_a_broken_link() {
        let home = crate::temp_dir("service-cli");
        let bin = home.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink("gone", bin.join("fake")).unwrap();
        let path = bin.to_str().unwrap();
        assert_eq!(expanded(&home, path, "fake"), None);
        for v in ["v9.1.0", "v22.0.1", "v23.1.2"] {
            let folder = home.join(".config/nvm/versions/node").join(v).join("bin");
            fs::create_dir_all(&folder).unwrap();
            let file = folder.join("fake");
            fs::write(&file, "").unwrap();
            if v != "v23.1.2" {
                fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let found = expanded(&home, path, "fake").unwrap();
        assert!(found.ends_with("/v22.0.1/bin"));
        assert_eq!(expanded(&home, &found, "fake"), None);
    }
}
