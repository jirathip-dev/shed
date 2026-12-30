use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use shed_core::runner;
use shed_proto::{ErrorCode, Install, Release, RpcError, Source, Stage, Swap, Tool};

#[cfg(target_os = "macos")]
const OS: &str = "apple-darwin";
#[cfg(not(target_os = "macos"))]
const OS: &str = "unknown-linux-gnu";

/// `tool`'s release asset for this machine: `<tool>-<arch>-<os>`.
#[must_use]
pub fn asset(tool: &str) -> String {
    format!("{tool}-{}-{OS}", std::env::consts::ARCH)
}

fn beside(dest: &Path, ext: &str) -> PathBuf {
    let mut path = OsString::from(dest);
    path.push(ext);
    path.into()
}

fn unstaged(check: &str, why: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::Unstaged, format!("{check}: {why}"))
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> RpcError + '_ {
    move |e| RpcError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
}

pub fn own(caller: Option<&Tool>, tool: Option<&str>, dest: Option<&Path>) -> Result<(), RpcError> {
    let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let shed = shed_core::host::exe().ok().map(|exe| ("shed", exe));
    let caller = caller.map(|t| (t.name.as_str(), t.exe.clone()));
    let mut ours = shed.into_iter().chain(caller);
    if ours.any(|(name, exe)| {
        tool.is_none_or(|t| t == name) && dest.is_none_or(|d| real(d) == real(&exe))
    }) {
        return Ok(());
    }
    let named = dest.map_or_else(
        || tool.unwrap_or_default().to_owned(),
        |d| d.display().to_string(),
    );
    Err(RpcError::new(
        ErrorCode::NotOwnBinary,
        format!("{named} is neither shed's own binary nor the tool this client named at hello"),
    ))
}

fn curl(url: &str) -> Result<Vec<u8>, String> {
    let ran = runner::output("curl", ["-fsSL", url], &[]).map_err(|e| format!("curl: {e}"))?;
    let err = String::from_utf8_lossy(&ran.stderr).trim().to_owned();
    ran.status.success().then_some(ran.stdout).ok_or(err)
}

/// The `<owner>/<repo>` of a GitHub releases page, `https://github.com/<owner>/<repo>/releases`.
#[must_use]
pub fn github(releases: &str) -> Option<&str> {
    let page = releases.strip_prefix("https://github.com/")?;
    let repo = page.strip_suffix("/releases")?;
    let (owner, name) = repo.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/')).then_some(repo)
}

fn url(src: &Source, file: &str) -> String {
    let (releases, tag) = (&src.releases, &src.tag);
    if releases.ends_with("/-/releases") {
        format!("{releases}/{tag}/downloads/{file}")
    } else if github(releases).is_some() {
        format!("{releases}/download/{tag}/{file}")
    } else {
        format!("{releases}/{tag}/{file}")
    }
}

fn sums(src: &Source) -> Result<Vec<u8>, RpcError> {
    let sums = curl(&url(src, "SHA256SUMS"));
    sums.map_err(|why| RpcError::new(ErrorCode::NoRelease, format!("{}: {why}", src.tag)))
}

fn release(tag: &str, sums: &[u8]) -> Release {
    let assets = (String::from_utf8_lossy(sums).lines())
        .filter_map(|l| {
            let (sum, name) = l.split_once(char::is_whitespace)?;
            Some((
                name.trim_start().trim_start_matches('*').to_owned(),
                sum.to_owned(),
            ))
        })
        .collect();
    Release {
        tag: tag.to_owned(),
        assets,
    }
}

pub fn find(src: &Source) -> Result<Release, RpcError> {
    Ok(release(&src.tag, &sums(src)?))
}

fn verify(signers: &Path, sums: &Path, sig: &Path) -> Result<(), String> {
    let script =
        "ssh-keygen -Y verify -f \"$1\" -I shed-release -n shed-release -s \"$2\" < \"$3\"";
    let args = [OsString::from("-c"), script.into(), "sh".into()];
    let args = args
        .into_iter()
        .chain([signers, sig, sums].map(OsString::from));
    let ran = runner::output("sh", args, &[]).map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&ran.stderr).trim().to_owned();
    ran.status.success().then_some(()).ok_or(said)
}

fn signed(src: &Source, signers: &Path, dest: &Path) -> Result<Release, RpcError> {
    let text = sums(src)?;
    let sig = curl(&url(src, "SHA256SUMS.sig"))
        .map_err(|e| unstaged("signature", format!("SHA256SUMS.sig: {e}")))?;
    let (sums_at, sig_at) = (beside(dest, ".sums"), beside(dest, ".sig"));
    let checked = fs::write(&sums_at, &text)
        .and_then(|()| fs::write(&sig_at, sig))
        .map_err(|e| e.to_string())
        .and_then(|()| verify(signers, &sums_at, &sig_at));
    fs::remove_file(&sums_at).ok();
    fs::remove_file(&sig_at).ok();
    checked.map_err(|e| unstaged("signature", e))?;
    Ok(release(&src.tag, &text))
}

fn version(exe: &Path) -> Option<String> {
    let ran = runner::output(exe, ["--version"], &[]).ok()?;
    let said = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
    ran.status.success().then_some(said)
}

fn is(exe: &Path, build: &str) -> Result<(), String> {
    match version(exe) {
        Some(said) if said.contains(build) => Ok(()),
        said => Err(format!(
            "{} --version says {said:?}, not {build}",
            exe.display()
        )),
    }
}

/// The `--version` line of `dest`, `dest.new` and `dest.prev`.
#[must_use]
pub fn ls(dest: &Path) -> Install {
    Install {
        live: version(dest),
        staged: version(&beside(dest, ".new")),
        prev: version(&beside(dest, ".prev")),
    }
}

pub(crate) fn hex<'b>(bytes: impl IntoIterator<Item = &'b u8>) -> String {
    use std::fmt::Write as _;

    bytes.into_iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").ok();
        hex
    })
}

fn sha256(file: &Path) -> Result<String, String> {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;

    let mut f = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16_384];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    Ok(hex(&hasher.finalize()))
}

fn fetch(p: &Stage, asset: &str, want: &str, part: &Path) -> Result<(), RpcError> {
    let bytes = curl(&url(&p.source, asset)).map_err(|e| unstaged("download", e))?;
    fs::write(part, bytes).map_err(|e| unstaged("download", e))?;
    let got = sha256(part).map_err(|e| unstaged("checksum", e))?;
    if got != want {
        let why = format!("{asset} is {got:?}, SHA256SUMS says {want}");
        return Err(unstaged("checksum", why));
    }
    fs::set_permissions(part, fs::Permissions::from_mode(0o755)).map_err(io(part))?;
    is(part, &p.build).map_err(|e| unstaged("version", e))
}

pub fn stage(p: &Stage) -> Result<Install, RpcError> {
    stage_with(p, None)
}

/// [`stage`] with `SHA256SUMS` first checked against its `SHA256SUMS.sig` by `signers`, an `ssh-keygen` allowed-signers file.
pub fn stage_signed(p: &Stage, signers: &Path) -> Result<Install, RpcError> {
    stage_with(p, Some(signers))
}

fn stage_with(p: &Stage, signers: Option<&Path>) -> Result<Install, RpcError> {
    let asset = asset(&p.source.tool);
    let release = match signers {
        Some(signers) => signed(&p.source, signers, &p.dest)?,
        None => find(&p.source)?,
    };
    let want = release.assets.get(&asset);
    let want = want.ok_or_else(|| unstaged("asset", format!("SHA256SUMS names no {asset}")))?;
    let new = beside(&p.dest, ".new");
    let verified =
        is(&new, &p.build).is_ok() && sha256(&new).ok().as_deref() == Some(want.as_str());
    if !verified {
        let part = beside(&p.dest, ".new.part");
        let fetched =
            fetch(p, &asset, want, &part).and_then(|()| fs::rename(&part, &new).map_err(io(&new)));
        if fetched.is_err() {
            fs::remove_file(&part).ok();
        }
        fetched?;
    }
    Ok(ls(&p.dest))
}

pub fn swap(p: &Swap) -> Result<Install, RpcError> {
    if is(&p.dest, &p.build).is_ok() {
        return Ok(ls(&p.dest));
    }
    let new = beside(&p.dest, ".new");
    is(&new, &p.build).map_err(|e| unstaged("version", e))?;
    let prev = beside(&p.dest, ".prev");
    fs::remove_file(&prev).ok();
    fs::hard_link(&p.dest, &prev).map_err(io(&prev))?;
    fs::rename(&new, &p.dest).map_err(io(&p.dest))?;
    Ok(ls(&p.dest))
}

pub fn back(dest: &Path) -> Result<Install, RpcError> {
    let prev = beside(dest, ".prev");
    if version(&prev).is_none() {
        return Err(unstaged(
            "version",
            format!("{} does not answer", prev.display()),
        ));
    }
    fs::rename(&prev, dest).map_err(io(dest))?;
    Ok(ls(dest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(path: &Path, said: &str) -> String {
        fs::write(path, format!("#!/bin/sh\necho '{said}'\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        sha256(path).unwrap()
    }

    #[test]
    fn only_a_repos_releases_page_on_github_is_a_github_source() {
        let repo = github("https://github.com/jirathip-dev/shed/releases");
        assert_eq!(repo, Some("jirathip-dev/shed"));
        for folder in [
            "https://github.com/jirathip-dev/shed/releases/download",
            "https://github.com/jirathip-dev/releases",
            "https://github.com/a/b/c/releases",
            "https://example.com/jirathip-dev/shed/releases",
            "https://gitlab.com/guyjrt/shed/-/releases",
        ] {
            assert_eq!(github(folder), None, "{folder}");
        }
    }

    #[test]
    fn a_staged_new_binary_with_the_right_version_but_the_wrong_checksum_is_fetched_again() {
        let dir = crate::temp_dir("install-new");
        let tag = dir.join("releases/v1");
        fs::create_dir_all(&tag).unwrap();
        let asset = asset("shed");
        let sum = script(&tag.join(&asset), "shed 1.0 (good)");
        fs::write(tag.join("SHA256SUMS"), format!("{sum}  {asset}\n")).unwrap();
        let dest = dir.join("shed");
        let new = beside(&dest, ".new");
        let planted = script(&new, "shed 1.0 (planted)");
        assert_ne!(planted, sum);
        let stage = Stage {
            source: Source {
                tool: "shed".into(),
                releases: format!("file://{}", dir.join("releases").display()),
                tag: "v1".into(),
            },
            build: "shed 1.0".into(),
            dest,
        };
        super::stage(&stage).unwrap();
        assert_eq!(sha256(&new).unwrap(), sum, "the planted .new was replaced");
        assert!(!beside(&stage.dest, ".new.part").exists());
    }
}
