#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use shed_accounts::check::{merge_quota, merge_usage, stale};
use shed_accounts::store::{Reading, Store, Unanswered};
use shed_catalog::Catalog;
use shed_core::redact::redact;
use shed_core::screen::{Screen, Size};
use shed_proto::flow::account as account_flow;
use shed_proto::{Account, AccountAdd, Hello, OLDEST_PROTOCOL, PROTOCOL, Provider, Usage, Window};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn temp(name: &str) -> Temp {
    let pid = shed_server::runner::pid();
    let dir = std::env::temp_dir().join(format!("shed-bug-seeds-{name}-{pid}"));
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).expect("temp dir");
    Temp(dir)
}

#[derive(Deserialize)]
struct SeedFile {
    bug: u64,
    #[serde(flatten)]
    case: SeedCase,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SeedCase {
    RedactWrap(RedactWrapSeed),
    RedactWrapSecret(RedactWrapSecretSeed),
    UsageProbe(UsageProbeSeed),
    AccountBackoff(AccountBackoffSeed),
    ProtocolWindow(ProtocolWindowSeed),
    ScreenRedraw(ScreenRedrawSeed),
    QuotaMerge(QuotaMergeSeed),
    Owned(OwnedSeed),
}

#[derive(Deserialize)]
struct RedactWrapSeed {
    widths: Vec<u16>,
    link: String,
    wide_prefix: String,
    wide_char: String,
    token: String,
}

#[derive(Deserialize)]
struct RedactWrapSecretSeed {
    prefix: String,
    keys: Vec<String>,
    secret: String,
    suffix: String,
}

#[derive(Deserialize)]
struct UsageProbeSeed {
    provider: String,
    required_command_parts: Vec<String>,
    sample_stdout: String,
    denied_stdout: String,
    now: u64,
    expected_ids: Vec<String>,
    expected_pcts: Vec<u32>,
}

#[derive(Deserialize)]
struct AccountBackoffSeed {
    base_at: u64,
    expected_waits: Vec<u64>,
    unauthed_at: u64,
}

#[derive(Deserialize)]
struct ProtocolWindowSeed {
    legacy_protocol: u32,
    flow_only_protocol: u32,
    peer_ranges: Vec<[u32; 2]>,
}

#[derive(Deserialize)]
struct ScreenRedrawSeed {
    rows: u16,
    cols: u16,
    chunk_sizes: Vec<usize>,
    frames: Vec<String>,
    expected_substring: String,
}

#[derive(Deserialize)]
struct QuotaMergeSeed {
    old_read_at: u64,
    new_read_at: u64,
    old_windows: Vec<SeedWindow>,
    new_windows: Vec<SeedWindow>,
    expected_ids: Vec<String>,
    expected_5h_reset_none: bool,
}

#[derive(Deserialize)]
struct OwnedSeed {
    owner: String,
}

#[derive(Deserialize)]
struct SeedWindow {
    id: String,
    used_pct: u32,
    resets_at: Option<u64>,
}

fn run_redact_wrap(s: &RedactWrapSeed) {
    let printed = format!("Open: {}", s.link);
    assert_eq!(redact(&printed, None), printed);
    for &cols in &s.widths {
        let wrapped: String = printed
            .chars()
            .collect::<Vec<_>>()
            .chunks(usize::from(cols))
            .map(String::from_iter)
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(redact(&wrapped, Some(cols)), wrapped, "cols={cols}");
    }
    let short_then_token = format!("Open https://example.test/cb?state=s1\n{}\nok", s.token);
    let expected_short = "Open https://example.test/cb?state=s1\n[redacted]\nok";
    assert_eq!(redact(&short_then_token, Some(80)), expected_short);
    let wide_screen = format!("{}\n{}{}", s.wide_prefix, s.wide_char, s.token);
    let width = u16::try_from(s.wide_prefix.len() + 1).expect("width fits u16");
    assert_eq!(redact(&wide_screen, Some(width)), wide_screen);
}

fn run_redact_wrap_secret(s: &RedactWrapSecretSeed) {
    for key in &s.keys {
        let url = format!("{}{key}={}{}", s.prefix, s.secret, s.suffix);
        let whole = redact(&url, None);
        assert_eq!(whole, format!("{}{key}=[redacted]{}", s.prefix, s.suffix));
        for cols in "https://".len()..=url.len() {
            let screen = url
                .as_bytes()
                .chunks(cols)
                .map(|c| std::str::from_utf8(c).expect("ascii seed"))
                .collect::<Vec<_>>()
                .join("\n");
            let shown = redact(&screen, Some(u16::try_from(cols).expect("cols fits u16")));
            assert_eq!(shown.replace('\n', ""), whole, "{key} cols={cols}");
            assert_eq!(
                shown.lines().count(),
                screen.lines().count(),
                "{key} cols={cols}"
            );
        }
    }
}

fn run_usage_probe(s: &UsageProbeSeed) {
    let record = Catalog::built_in_ref()
        .by_agent(&s.provider)
        .expect("built-in provider");
    let probe = record.usage.as_ref().expect("usage probe");
    for part in &s.required_command_parts {
        assert!(
            probe.command.contains(part.as_str()),
            "missing {part} in {}",
            probe.command
        );
    }
    let parsed = record
        .read_usage(&s.sample_stdout, s.now)
        .expect("parsed usage");
    let ids: Vec<&str> = parsed.windows.iter().map(|w| w.id.as_str()).collect();
    let pcts: Vec<u32> = parsed.windows.iter().map(|w| w.used_pct).collect();
    assert_eq!(ids, s.expected_ids);
    assert_eq!(pcts, s.expected_pcts);
    assert_eq!(record.read_usage(&s.denied_stdout, s.now), None);
}

fn run_account_backoff(s: &AccountBackoffSeed) {
    let provider = Provider {
        agent: "fake".into(),
        ..Provider::default()
    };
    for (idx, &wait) in s.expected_waits.iter().enumerate() {
        let tries = u32::try_from(idx).expect("tries");
        let retry_at = Unanswered {
            at: s.base_at,
            tries,
        }
        .retry_at();
        assert_eq!(retry_at, s.base_at + wait, "tries={tries}");
        let acct = Account {
            provider: "fake".into(),
            name: "work".into(),
            retry_at: Some(retry_at),
            flow: Some(shed_proto::flow::Flow {
                state: account_flow::State::SignedIn,
                since: s.base_at,
                row: "A1".into(),
                stuck: None,
            }),
            ..Account::default()
        };
        assert!(!stale(&provider, &acct, retry_at - 1), "tries={tries}");
        assert!(stale(&provider, &acct, retry_at), "tries={tries}");
    }
    let dir = temp("bug-763");
    let store = Store::beside(&dir.0.join("state.json"));
    let mut p = provider;
    p.config_dir_var = Some("FAKE_HOME".into());
    let add = AccountAdd {
        provider: "fake".into(),
        name: "work".into(),
        ..AccountAdd::default()
    };
    store.add(&p, &add).expect("added");
    let ready = |checked_at| Reading {
        signed_in: true,
        checked_at: Some(checked_at),
        line: "in".into(),
        ..Reading::default()
    };
    store
        .keep(&p, "work", ready(s.unauthed_at - 10))
        .expect("kept");
    store
        .unauthed(&p, "work", "s", s.unauthed_at)
        .expect("unauthed");
    store.keep(&p, "work", ready(s.unauthed_at)).expect("same");
    assert_eq!(
        store
            .account(&p, "work")
            .expect("acct")
            .flow
            .map(|f| f.state),
        Some(account_flow::State::SignedOut)
    );
    store
        .keep(&p, "work", ready(s.unauthed_at + 1))
        .expect("later");
    assert_eq!(
        store
            .account(&p, "work")
            .expect("acct")
            .flow
            .map(|f| f.state),
        Some(account_flow::State::SignedIn)
    );
}

fn run_protocol_window(s: &ProtocolWindowSeed) {
    assert!(OLDEST_PROTOCOL <= s.legacy_protocol);
    assert!(s.legacy_protocol < s.flow_only_protocol);
    assert!(s.flow_only_protocol <= PROTOCOL);
    for &[min, max] in &s.peer_ranges {
        let peer = Hello {
            product: "shed".into(),
            protocol: max,
            oldest: Some(min),
            ..Hello::ours()
        };
        assert!(peer.compatible(), "range {min}..={max}");
        let negotiated = Hello::answer(&peer).protocol;
        assert_eq!(negotiated, max.min(PROTOCOL), "range {min}..={max}");
    }
    let too_new = Hello {
        product: "shed".into(),
        protocol: PROTOCOL + 2,
        oldest: Some(PROTOCOL + 1),
        ..Hello::ours()
    };
    assert!(!too_new.compatible());
    let other_app = Hello {
        product: "other".into(),
        ..Hello::ours()
    };
    assert!(!other_app.compatible());
}

fn run_screen_redraw(s: &ScreenRedrawSeed) {
    let size = Size {
        rows: s.rows,
        cols: s.cols,
    };
    let whole: Vec<u8> = s
        .frames
        .iter()
        .flat_map(String::as_bytes)
        .copied()
        .collect();
    let mut reference = Screen::new(size, 64);
    reference.feed(&whole);
    let want = reference.text();
    assert!(want.contains(&s.expected_substring), "{want:?}");
    for &step in &s.chunk_sizes {
        let mut chunked = Screen::new(size, 64);
        for slice in whole.chunks(step) {
            chunked.feed(slice);
        }
        assert_eq!(chunked.text(), want, "chunk_size={step}");
    }
}

fn run_quota_merge(s: &QuotaMergeSeed) {
    let to_win = |w: &SeedWindow| Window {
        id: w.id.clone(),
        used_pct: w.used_pct,
        resets_at: w.resets_at,
    };
    let old = Usage {
        windows: s.old_windows.iter().map(to_win).collect(),
        read_at: s.old_read_at,
        extra: None,
    };
    let next = Usage {
        windows: s.new_windows.iter().map(to_win).collect(),
        read_at: s.new_read_at,
        extra: None,
    };
    let merged_usage = merge_usage(Some(old.clone()), next.clone());
    if s.expected_5h_reset_none {
        let w5h = merged_usage
            .windows
            .iter()
            .find(|w| w.id == "5h")
            .expect("5h window");
        assert_eq!(w5h.resets_at, None);
    }
    let merged_quota = merge_quota(Some(old), next);
    let ids: Vec<&str> = merged_quota.windows.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, s.expected_ids);
}

fn run_owned(bug: u64, s: &OwnedSeed) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let owner = fs::read_to_string(root.join(&s.owner)).expect("seed owner");
    let seed = format!("tests/seeds/bug-{bug}.toml");
    assert!(owner.contains(&seed), "{} never reads {seed}", s.owner);
}

fn execute_seed(path: &Path) -> u64 {
    let raw = fs::read_to_string(path).expect("read seed");
    let seed: SeedFile = toml::from_str(&raw).expect("parse seed");
    let expected_name = format!("bug-{}.toml", seed.bug);
    assert_eq!(
        path.file_name().and_then(|n| n.to_str()),
        Some(expected_name.as_str()),
        "seed filename must match bug number"
    );
    match &seed.case {
        SeedCase::RedactWrap(s) => run_redact_wrap(s),
        SeedCase::RedactWrapSecret(s) => run_redact_wrap_secret(s),
        SeedCase::UsageProbe(s) => run_usage_probe(s),
        SeedCase::AccountBackoff(s) => run_account_backoff(s),
        SeedCase::ProtocolWindow(s) => run_protocol_window(s),
        SeedCase::ScreenRedraw(s) => run_screen_redraw(s),
        SeedCase::QuotaMerge(s) => run_quota_merge(s),
        SeedCase::Owned(s) => run_owned(seed.bug, s),
    }
    seed.bug
}

#[test]
fn deterministic_bug_seed_corpus_runs_every_seed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/seeds");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("seeds dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "seed corpus must not be empty");
    let bugs: Vec<u64> = paths.iter().map(|p| execute_seed(p)).collect();
    assert_eq!(bugs, [403, 740, 763, 767, 781, 806, 811, 817, 822, 838]);
}
