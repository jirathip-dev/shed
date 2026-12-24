use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context as _, bail};
use serde_json::{Value, json};
use shed_client::Conn;
use shed_server::install::{self, asset};
use shed_server::proto::{BUILD, Handover, Method, Source, Stage, Swap, VERSION};
use shed_server::runner;
use shed_server::{Paths, config};

const SIGNERS: &str = include_str!("../release/allowed_signers");

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version([u64; 3]);

impl Version {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|p| {
            let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| p.parse().ok()).flatten()
        });
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(version))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

#[derive(Debug)]
pub struct Unreachable(String);

impl fmt::Display for Unreachable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unreachable {}

fn unreachable(url: &str, why: &dyn fmt::Display) -> Unreachable {
    Unreachable(format!("update source {url}: {why}"))
}

fn get(url: &str) -> Result<String, Unreachable> {
    let ran = runner::output("curl", ["-fsSL", url], &[]);
    let ran = ran.map_err(|e| unreachable(url, &format!("curl: {e}")))?;
    if !ran.status.success() {
        let err = String::from_utf8_lossy(&ran.stderr);
        return Err(unreachable(url, &err.trim()));
    }
    Ok(String::from_utf8_lossy(&ran.stdout).into_owned())
}

fn github_get(url: &str) -> Result<String, Unreachable> {
    let args = ["-sSL", "--compressed", "-w", "\n%{http_code}", url];
    let ran = runner::output("curl", args, &[]);
    let ran = ran.map_err(|e| unreachable(url, &format!("curl: {e}")))?;
    if !ran.status.success() {
        let err = String::from_utf8_lossy(&ran.stderr);
        return Err(unreachable(url, &err.trim()));
    }
    let said = String::from_utf8_lossy(&ran.stdout);
    let (body, code) = said.rsplit_once('\n').unwrap_or(("", &said));
    if code == "200" {
        return Ok(body.to_owned());
    }
    let body: Value = serde_json::from_str(body).unwrap_or_default();
    let why = body.get("message").and_then(Value::as_str);
    let why = why.and_then(|m| m.lines().next()).unwrap_or("no reason");
    if code == "429" || why.to_ascii_lowercase().contains("rate limit") {
        let limit = "GitHub limits each address, shared by every host behind it";
        return Err(unreachable(
            url,
            &format!("rate limited (HTTP {code}): {limit}"),
        ));
    }
    Err(unreachable(url, &format!("HTTP {code}: {why}")))
}

fn tags(
    feed: &str,
    get: fn(&str) -> Result<String, Unreachable>,
    enough: impl Fn(&[String]) -> bool,
) -> Result<Vec<String>, Unreachable> {
    let mut tags = Vec::new();
    for page in 1..=50 {
        let url = if page == 1 {
            format!("{feed}?per_page=100")
        } else {
            format!("{feed}?per_page=100&page={page}")
        };
        let list: Vec<Value> =
            serde_json::from_str(&get(&url)?).map_err(|e| unreachable(&url, &e))?;
        let is = |r: &Value, key| r.get(key).and_then(Value::as_bool) == Some(true);
        tags.extend(
            list.iter()
                .filter(|r| !is(r, "draft") && !is(r, "prerelease"))
                .filter_map(|r| r.get("tag_name")?.as_str())
                .map(str::to_owned),
        );
        if list.len() < 100 || enough(&tags) {
            break;
        }
    }
    Ok(tags)
}

fn gitlab_tags(project: &str) -> Result<Vec<String>, Unreachable> {
    let (scheme, rest) = project.split_once("://").unwrap_or(("https", project));
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let id = path.replace('/', "%2F");
    let feed = format!("{scheme}://{host}/api/v4/projects/{id}/releases");
    tags(&feed, get, |_| false)
}

fn newest(names: &[String], pin: Option<Version>) -> Option<Version> {
    let versions = names
        .iter()
        .filter_map(|n| Version::parse(n.strip_prefix('v')?));
    versions.filter(|v| pin.is_none_or(|pin| *v <= pin)).max()
}

fn release(source: &str, pin: Option<Version>) -> Result<Option<Version>, Unreachable> {
    let names: Vec<String> = if let Some(dir) = source.strip_prefix("file://") {
        let entries = fs::read_dir(dir).map_err(|e| unreachable(source, &e))?;
        (entries.filter_map(|e| e.ok()?.file_name().into_string().ok())).collect()
    } else if let Some(project) = source.strip_suffix("/-/releases") {
        gitlab_tags(project)?
    } else if let Some(repo) = install::github(source) {
        let feed = format!("https://api.github.com/repos/{repo}/releases");
        tags(&feed, github_get, |tags| newest(tags, pin).is_some())?
    } else {
        let page = get(&format!("{source}/"))?;
        let words = page.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'));
        words.map(str::to_owned).collect()
    };
    Ok(newest(&names, pin))
}

fn published(to: Version) -> Result<(), String> {
    let url = format!("{}/sh/ed/shed-client", config::update_crates());
    let index = get(&url).map_err(|e| e.0.replacen("update source", "crates index", 1))?;
    let vers = |line: &str| {
        let entry: Value = serde_json::from_str(line).ok()?;
        entry.get("vers")?.as_str().map(str::to_owned)
    };
    let to = to.to_string();
    if index
        .lines()
        .any(|line| vers(line).as_deref() == Some(to.as_str()))
    {
        return Ok(());
    }
    Err(format!("shed-client {to} is not in {url}"))
}

fn signers(dir: &Path) -> anyhow::Result<PathBuf> {
    if let Some(file) = config::update_signers() {
        return Ok(file);
    }
    let file = dir.join("allowed_signers");
    fs::write(&file, SIGNERS).with_context(|| file.display().to_string())?;
    Ok(file)
}

fn hand_over(serve: Option<Conn>, to: &str) -> String {
    match serve.map(|mut c| c.call::<_, Handover>(Method::Handover, &json!({"build": to}))) {
        None => "not running".to_owned(),
        Some(Ok(_)) => "handed over".to_owned(),
        Some(Err(e)) => format!("pending ({e}); the next pass asks again"),
    }
}

enum Target {
    Off(String),
    Current(String),
    Release(Version, String),
}

fn target(paths: &Paths, dry: bool) -> anyhow::Result<Target> {
    let update = config::update(&paths.config).map_err(anyhow::Error::msg)?;
    if !update.enabled {
        let at = paths.config.display();
        return Ok(Target::Off(format!(
            "off: [update] enabled = false in {at}"
        )));
    }
    if dry {
        crate::out::line(format_args!("source   {}", update.source));
    }
    let pin = update.pin.as_deref().map(|pin| {
        Version::parse(pin).with_context(|| format!("[update] pin = {pin:?}: not <x.y.z>"))
    });
    let pin = pin.transpose()?;
    let running = Version::parse(VERSION).with_context(|| format!("this build's {VERSION}"))?;
    let newest = release(&update.source, pin)?;
    let held = pin.map(|pin| format!(", pinned to {pin}"));
    match newest.filter(|v| *v > running) {
        Some(to) => Ok(Target::Release(to, update.source)),
        None => Ok(Target::Current(format!(
            "up to date on {VERSION} ({BUILD}){}",
            held.unwrap_or_default()
        ))),
    }
}

pub fn pass(
    paths: &Paths,
    dir: &Path,
    exe: &Path,
    dry: bool,
    force: bool,
) -> anyhow::Result<String> {
    if let Ok(meta) = fs::metadata(dir.join("paused")) {
        let since = meta.modified()?.duration_since(UNIX_EPOCH)?.as_secs();
        return Ok(format!("paused since {since}; shed self-update --resume"));
    }
    let (to, releases) = match target(paths, dry)? {
        Target::Release(to, releases) => (to, releases),
        Target::Off(line) => return Ok(line),
        Target::Current(line) => {
            let serve = Conn::connect(&paths.socket).ok();
            let serving = serve.as_ref().map(|c| c.server().build.clone());
            return Ok(match serving.filter(|b| b != BUILD) {
                None => line,
                Some(b) if dry => format!("would    hand serve over from {b}"),
                Some(_) => format!("serve {} on {BUILD}", hand_over(serve, BUILD)),
            });
        }
    };
    if !dry {
        crate::service::migrate_updater()?;
    }
    let tag = format!("v{to}");
    if dry {
        crate::out::line(format_args!("target   {tag}"));
    }
    if !force && let Err(why) = published(to) {
        return Ok(format!(
            "held: crates not published: {tag}: {why}; shed self-update --force installs it anyway"
        ));
    }
    let source = Source {
        tool: "shed".to_owned(),
        releases,
        tag: tag.clone(),
    };
    if let Err(why) = install::find(&source) {
        return Ok(format!("waiting for {tag}: {why}"));
    }
    if dry {
        let asset = asset("shed");
        return Ok(format!(
            "would    fetch {asset}, verify, check, swap, hand over"
        ));
    }
    let (dest, version) = (exe.to_owned(), format!("shed {to} ("));
    let build = version.clone();
    let staged = install::stage_signed(
        &Stage {
            source,
            build,
            dest,
        },
        &signers(dir)?,
    );
    let staged = staged.context(tag.clone())?.staged.unwrap_or_default();
    let build = staged
        .rsplit_once('(')
        .and_then(|(_, b)| b.strip_suffix(')'));
    let build = build.unwrap_or_default().to_owned();
    let mut serve = Conn::connect(&paths.socket).ok();
    let serve_exe = serve.as_ref().and_then(|c| c.server().exe.clone());
    if let Some(theirs) = serve_exe.map(|e| fs::canonicalize(&e).unwrap_or(e))
        && theirs != exe
    {
        let (theirs, ours) = (theirs.display(), exe.display());
        bail!("serve runs {theirs}, not {ours}; run {theirs} self-update");
    }
    let mut candidate = exe.as_os_str().to_os_string();
    candidate.push(".new");
    let check = json!({"build": build, "candidate": PathBuf::from(candidate)});
    let checked = (serve.as_mut().filter(|_| !force))
        .map(|c| c.call::<_, Handover>(Method::HandoverCheck, &check));
    if let Some(Err(e)) = checked {
        return Ok(format!("deferred {tag}: {e}; staged, nothing swapped"));
    }
    install::swap(&Swap {
        dest: exe.to_owned(),
        build: version,
    })?;
    let served = hand_over(serve, &build);
    Ok(format!(
        "updated {VERSION} ({BUILD}) -> {to} ({build}); serve {served}"
    ))
}

pub fn last(paths: &Paths) -> Option<String> {
    let text = fs::read(paths.state.with_file_name("update/status.json")).ok()?;
    let status: Value = serde_json::from_slice(&text).ok()?;
    status.get("why").and_then(Value::as_str).map(str::to_owned)
}
