#![cfg(test)]

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use serde::Deserialize;
use shed_accounts::check::{drift, merge_quota, merge_usage, stale};
use shed_accounts::store::{Reading, Store, Unanswered};
use shed_catalog::Catalog;
use shed_core::proctree::{ProcessInfo, tree};
use shed_core::redact::redact;
use shed_core::screen::{Screen, Size};
use shed_host::stale_lock;
use shed_pattern::{Finder, Flags, Pattern};
use shed_proto::flow::{
    Table, Tracker, account as account_flow, drain, key, link, machine, terminal,
};
use shed_proto::{
    Account, AccountAdd, Cost, CredentialsRecord, Drift, EventKind, Hello, Money, OLDEST_PROTOCOL,
    PROTOCOL, Provider, Tokens, Usage, Window,
};
use shed_script::vm::{Limits, Run, Step};
use shed_script::{Call, Host, Program};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn temp(name: &str) -> Temp {
    let pid = shed_host::runner::pid();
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
    FlowSchedule(FlowScheduleSeed),
    CacheShare(CacheShareSeed),
    CostSum(CostSumSeed),
    LoginDrift(LoginDriftSeed),
    StaleLock(StaleLockSeed),
    WireFields(WireFieldsSeed),
    ProcessTree(ProcessTreeSeed),
    World(WorldSeed),
    FoldedLetters(FoldedLettersSeed),
    ScriptReads(ScriptReadsSeed),
    KeyLiterals(KeyLiteralsSeed),
    CheckedAgain(CheckedAgainSeed),
    LimitQuoted(LimitQuotedSeed),
}

#[derive(Deserialize)]
struct WorldSeed {
    world: Vec<toml::Table>,
}

#[derive(Deserialize)]
struct FoldedLettersSeed {
    wrappers: Vec<String>,
    cases: Vec<FoldedLetter>,
}

#[derive(Deserialize)]
struct FoldedLetter {
    letter: String,
    r#as: Vec<String>,
    not: Vec<String>,
}

#[derive(Deserialize)]
struct ScriptReadsSeed {
    of: Vec<String>,
    at: Vec<String>,
}

#[derive(Deserialize)]
struct KeyLiteralsSeed {
    rule: Vec<KeyRule>,
}

#[derive(Deserialize)]
struct KeyRule {
    pattern: Vec<String>,
    caught: Vec<String>,
}

#[derive(Deserialize)]
struct CheckedAgainSeed {
    checked_at: u64,
    within: u64,
}

#[derive(Deserialize)]
struct LimitQuotedSeed {
    leads: Vec<String>,
    real: Vec<String>,
    quoted: Vec<String>,
}

#[derive(Deserialize)]
struct ProcessTreeSeed {
    cases: Vec<ProcessTreeCase>,
}

#[derive(Deserialize)]
struct ProcessTreeCase {
    root: i32,
    known: BTreeSet<i32>,
    procs: Vec<[i32; 3]>,
    tree: Vec<i32>,
}

#[derive(Deserialize)]
struct LoginDriftSeed {
    missing: i32,
    cases: Vec<LoginDriftCase>,
}

#[derive(Deserialize)]
struct LoginDriftCase {
    file: Option<String>,
    prints: String,
    #[serde(default)]
    exit: i32,
    drift: Drift,
    signed_in: bool,
}

#[derive(Deserialize)]
struct StaleLockSeed {
    provider: String,
    file: String,
    secs: u64,
    cases: Vec<StaleLockCase>,
}

#[derive(Deserialize)]
struct StaleLockCase {
    is: LockKind,
    #[serde(default)]
    text: String,
    age: u64,
    stale: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LockKind {
    File,
    Folder,
    Link,
    Missing,
}

#[derive(Deserialize)]
struct WireFieldsSeed {
    answers: Vec<WireAnswer>,
}

#[derive(Deserialize)]
struct WireAnswer {
    method: String,
    has: Vec<String>,
    gone: Vec<String>,
}

#[derive(Deserialize)]
struct FlowScheduleSeed {
    schedule: Vec<Schedule>,
}

#[derive(Deserialize)]
struct Schedule {
    flow: String,
    #[serde(default)]
    start: u64,
    start_back: Option<u64>,
    steps: Vec<FlowStep>,
}

#[derive(Deserialize)]
struct FlowStep {
    #[serde(default)]
    at: u64,
    back: Option<u64>,
    fact: Option<String>,
    row: Option<String>,
    stuck: Option<String>,
    state: Option<String>,
    due: Option<u64>,
    due_back: Option<u64>,
}

#[derive(Deserialize)]
struct CacheShareSeed {
    cases: Vec<CacheShareCase>,
}

#[derive(Deserialize)]
struct CacheShareCase {
    input: u64,
    cache_read: u64,
    cache_write: u64,
    share: Option<u64>,
}

#[derive(Deserialize)]
struct CostSumSeed {
    cases: Vec<CostSumCase>,
}

#[derive(Deserialize)]
struct CostSumCase {
    a: f64,
    b: f64,
    b_currency: Option<String>,
    sum: Option<f64>,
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
        ..store.reading(&p, "work")
    };
    store
        .keep(&p, "work", ready(s.unauthed_at - 10))
        .expect("kept");
    let id = store.reading(&p, "work").id;
    store
        .unauthed(&p, "work", id.as_deref(), "s", s.unauthed_at)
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

fn time(at: u64, back: Option<u64>) -> u64 {
    back.map_or(at, |b| u64::MAX - b)
}

fn snake(debug: &str) -> String {
    let mut out = String::new();
    for c in debug.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn run_schedule<T: Table>(s: &Schedule) {
    let mut tracker = Tracker::<T>::new(time(s.start, s.start_back));
    for (n, step) in s.steps.iter().enumerate() {
        let at = format!("{} step {n}", s.flow);
        let now = time(step.at, step.back);
        let fired = match &step.fact {
            Some(name) => {
                let fact = T::FACTS
                    .iter()
                    .copied()
                    .find(|f| snake(&format!("{f:?}")) == *name)
                    .unwrap_or_else(|| panic!("{at}: no fact {name}"));
                Some(tracker.on(fact, now))
            }
            None => tracker.tick(now),
        };
        let got = fired.map(|f| (f.row.id.to_owned(), f.stuck.map(str::to_owned)));
        let want = step.row.clone().map(|r| (r, step.stuck.clone()));
        assert_eq!(got, want, "{at}: fired");
        if let Some(state) = &step.state {
            let wire = serde_json::to_value(tracker.state()).expect("state");
            assert_eq!(wire.as_str(), Some(state.as_str()), "{at}: state");
        }
        let due = step.due.or(step.due_back.map(|b| u64::MAX - b));
        if due.is_some() {
            assert_eq!(tracker.due(), due, "{at}: due");
        }
    }
}

fn run_flow_schedule(s: &FlowScheduleSeed) {
    for schedule in &s.schedule {
        match schedule.flow.as_str() {
            "terminal" => run_schedule::<terminal::Terminal>(schedule),
            "link" => run_schedule::<link::Link>(schedule),
            "machine" => run_schedule::<machine::Machine>(schedule),
            "drain" => run_schedule::<drain::Drain>(schedule),
            "account" => run_schedule::<account_flow::Account>(schedule),
            "key" => run_schedule::<key::Key>(schedule),
            other => panic!("no flow {other}"),
        }
    }
}

fn run_cache_share(s: &CacheShareSeed) {
    for c in &s.cases {
        let tokens = Tokens {
            input: c.input,
            cache_read: c.cache_read,
            cache_write: c.cache_write,
            output: 0,
        };
        assert_eq!(tokens.cache_share(), c.share, "{tokens:?}");
    }
}

fn run_cost_sum(s: &CostSumSeed) {
    let usd = |amount: f64, currency: &str| Money {
        amount,
        currency: currency.to_owned(),
    };
    for c in &s.cases {
        let b_currency = c.b_currency.as_deref().unwrap_or("USD");
        let got = Cost::of(Some(usd(c.a, "USD"))).plus(Some(usd(c.b, b_currency)));
        let want = Cost::of(c.sum.map(|sum| usd(sum, "USD")));
        assert_eq!(got, want, "{} + {} {b_currency}", c.a, c.b);
    }
}

async fn run_login_drift(s: &LoginDriftSeed) {
    let dir = temp("bug-295");
    let store = Store::beside(&dir.0.join("state.json"));
    for (n, c) in s.cases.iter().enumerate() {
        let script = format!("printf %s \"$1\"; exit {}", c.exit);
        let keychain = ["sh", "-c", &script, "{service}", &c.prints];
        let provider = Provider {
            agent: format!("fake-{n}"),
            config_dir_var: Some("FAKE_HOME".into()),
            credentials: Some(CredentialsRecord {
                file: "login".into(),
                default_dir: ".fake".into(),
                service: "Fake".into(),
                folder_hash: 8,
                keychain: keychain.map(str::to_owned).to_vec(),
                missing: s.missing,
            }),
            ..Provider::default()
        };
        let add = AccountAdd {
            provider: provider.agent.clone(),
            name: "work".into(),
            ..AccountAdd::default()
        };
        let added = store.add(&provider, &add).expect("added");
        if let Some(text) = &c.file {
            let folder = added.folder.expect("its folder");
            fs::write(folder.join("login"), text).expect("login file");
        }
        let signed = Reading {
            signed_in: true,
            checked_at: Some(1),
            ..store.reading(&provider, "work")
        };
        store.keep(&provider, "work", signed).expect("kept");
        let found = drift(&store, &provider, "work", &dir.0).await;
        assert_eq!(found.expect("checked"), Some(c.drift), "case {n}");
        let account = store.account(&provider, "work").expect("account");
        let state = account.flow.map(|f| f.state);
        assert_eq!(account.drift, Some(c.drift), "case {n}");
        assert_eq!(
            state == Some(account_flow::State::SignedIn),
            c.signed_in,
            "case {n}: {state:?}"
        );
    }
}

fn run_stale_lock(s: &StaleLockSeed) {
    let record = Catalog::built_in_ref()
        .by_agent(&s.provider)
        .expect("built-in provider");
    let lock = record.stale_lock.as_ref().expect("a stale lock record");
    assert_eq!((lock.file.as_str(), lock.secs), (s.file.as_str(), s.secs));
    for (n, c) in s.cases.iter().enumerate() {
        let dir = temp(&format!("bug-385-{n}"));
        let path = dir.0.join(&s.file);
        let at = 1_000_000;
        let dated = |path: &Path| {
            fs::write(path, &c.text).expect("write");
            let file = fs::File::options().write(true).open(path).expect("open");
            file.set_modified(UNIX_EPOCH + Duration::from_secs(at))
                .expect("date");
        };
        let mut now = at + c.age;
        match c.is {
            LockKind::File => dated(&path),
            LockKind::Link => {
                let target = dir.0.join("target");
                dated(&target);
                std::os::unix::fs::symlink(target, &path).expect("link");
                now = u64::MAX;
            }
            LockKind::Folder => {
                fs::create_dir(&path).expect("folder");
                now = u64::MAX;
            }
            LockKind::Missing => {}
        }
        let found = stale_lock::found(record, &dir.0, now);
        let want = c.stale.then(|| EventKind::LockCleared {
            path: path.clone(),
            size: 0,
            age_secs: c.age,
        });
        assert_eq!(found, want, "case {n}: {:?} aged {}", c.is, c.age);
        assert_eq!(
            fs::symlink_metadata(&path).is_ok(),
            !matches!(c.is, LockKind::Missing),
            "case {n}: a look removes nothing"
        );
        assert_eq!(stale_lock::found(&Provider::default(), &dir.0, now), None);
    }
}

fn run_wire_fields(s: &WireFieldsSeed) {
    let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/protocol.md");
    let doc = fs::read_to_string(doc).expect("the generated protocol doc");
    for a in &s.answers {
        let (_, section) = doc
            .split_once(&format!("### `{}`\n", a.method))
            .expect("the method's section");
        let line = section
            .lines()
            .take_while(|l| !l.starts_with("### "))
            .find(|l| l.starts_with(r#"{"jsonrpc":"2.0","id":1,"result":"#))
            .expect("an example answer");
        let answer: serde_json::Value = serde_json::from_str(line).expect("JSON");
        let result = answer.get("result").expect("a result");
        for at in &a.has {
            assert!(result.pointer(at).is_some(), "{} has no {at}", a.method);
        }
        for at in &a.gone {
            assert_eq!(result.pointer(at), None, "{} still has {at}", a.method);
        }
    }
}

fn run_process_tree(s: &ProcessTreeSeed) {
    for c in &s.cases {
        let procs: Vec<ProcessInfo> = (c.procs.iter())
            .map(|&[pid, ppid, pgid]| ProcessInfo {
                pid,
                ppid,
                pgid,
                rss_bytes: 0,
                cpu: Duration::ZERO,
                elapsed: Duration::ZERO,
                zombie: false,
            })
            .collect();
        let found = tree(&procs, c.root, &c.known);
        let pids: Vec<i32> = found.iter().map(|p| p.pid).collect();
        assert_eq!(pids, c.tree, "root {}", c.root);
    }
}

fn run_folded_letters(s: &FoldedLettersSeed) {
    let folds = |ignore_case| Flags {
        ignore_case,
        ..Flags::default()
    };
    let plain = ('a'..='z').flat_map(|lower| {
        let both = [lower, lower.to_ascii_uppercase()].map(String::from);
        let other = if lower == 'z' { "y" } else { "z" };
        both.clone().map(|letter| FoldedLetter {
            letter,
            r#as: both.to_vec(),
            not: vec![other.to_owned()],
        })
    });
    let plain: Vec<_> = plain.collect();
    for c in s.cases.iter().chain(&plain) {
        for way in s.wrappers.iter().map(|w| w.replace("{}", &c.letter)) {
            let [exact, folded] =
                [false, true].map(|f| Pattern::with(&way, folds(f)).expect("a pattern"));
            let finder = Finder::new(folded.needles(), true);
            for text in &c.r#as {
                let within = format!("- {text}.");
                assert!(folded.is_match(&within), "{way} on {within}");
                let line = finder
                    .as_ref()
                    .is_none_or(|f| f.find(within.as_bytes(), 0).is_some());
                assert!(line, "{way}: no needle in {within}");
                assert_eq!(exact.is_match(text), *text == c.letter, "{way} on {text}");
            }
            for text in &c.not {
                assert!(!folded.is_match(text), "{way} on {text}");
            }
        }
    }
}

struct NoCalls;

impl Host for NoCalls {
    fn call(&self, method: &str, _: serde_json::Value) -> Call<'_> {
        panic!("the seed called {method}")
    }
}

fn run_script_reads(s: &ScriptReadsSeed) {
    for of in &s.of {
        for at in &s.at {
            let code = format!("return {of}[{at}] === undefined");
            let program = Program::parse(&code).expect("a script");
            let mut run = Run::new(&program, Limits::default(), &NoCalls);
            let Step::Done(outcome) = run.step() else {
                panic!("{code}: it waits");
            };
            assert_eq!(outcome, Ok(serde_json::Value::Bool(true)), "{code}");
        }
    }
}

fn git_command(repo: &Path, args: &[&str]) -> Command {
    let mut git = Command::new("git");
    git.args(args)
        .current_dir(repo)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    git
}

fn git(repo: &Path, args: &[&str]) -> Vec<u8> {
    let out = git_command(repo, args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    out.stdout
}

struct Tracked {
    blob: String,
    path: String,
}

fn tracked_files(repo: &Path) -> Vec<Tracked> {
    let listed = String::from_utf8(git(repo, &["ls-files", "--stage", "-z"])).expect("UTF-8");
    let entries = listed.split_terminator('\0');
    entries
        .map(|entry| entry.split_once('\t').expect("a mode and a path"))
        .filter(|(staged, _)| staged.starts_with("100"))
        .map(|(staged, path)| Tracked {
            blob: staged.split(' ').nth(1).expect("a blob").to_owned(),
            path: path.to_owned(),
        })
        .collect()
}

fn key_shaped(repo: &Path, files: &[Tracked], rules: &[Pattern]) -> Result<Vec<String>, String> {
    let mut git = git_command(repo, &["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git runs");
    let mut ask = git.stdin.take().expect("its input");
    let mut told = BufReader::new(git.stdout.take().expect("its output"));
    let mut found = Vec::new();
    let mut unread = None;
    for Tracked { blob, path } in files {
        writeln!(ask, "{blob}").expect("asked");
        let mut head = String::new();
        told.read_line(&mut head).expect("an answer");
        let size = head.trim_end().strip_prefix(&format!("{blob} blob "));
        let Some(size) = size.and_then(|n| n.parse::<usize>().ok()) else {
            unread = Some(format!("{path} is not read: {}", head.trim_end()));
            break;
        };
        let mut bytes = vec![0; size + 1];
        told.read_exact(&mut bytes).expect("the whole blob");
        let text = String::from_utf8_lossy(&bytes[..size]);
        if rules.iter().any(|r| r.is_match(&text)) {
            found.push(path.clone());
        }
    }
    drop(ask);
    assert!(git.wait().expect("git ends").success(), "git cat-file");
    unread.map_or(Ok(found), Err)
}

fn run_key_literals(s: &KeyLiteralsSeed) {
    let rules: Vec<Pattern> = (s.rule.iter())
        .map(|rule| {
            let pattern = Pattern::new(&rule.pattern.concat()).expect("a pattern");
            let caught = rule.caught.concat();
            assert!(pattern.is_match(&caught), "{caught} is let through");
            pattern
        })
        .collect();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = tracked_files(&repo);
    for file in ["README.md", "crates/shed-server/tests/bug_seeds.rs"] {
        assert!(
            files.iter().any(|f| f.path == file),
            "{file} is not looked at"
        );
    }
    assert_eq!(
        key_shaped(&repo, &files, &rules),
        Ok(Vec::new()),
        "the mirror push refuses a key-shaped literal, build it at run time"
    );
}

#[test]
fn bug_842_the_mirror_guard_reads_what_git_tracks_and_nothing_a_link_leads_to() {
    let rules = [Pattern::new("KEY[0-9]{4}").expect("a pattern")];
    let (dir, away) = (temp("mirror"), temp("mirror-outside"));
    let (repo, outside) = (&dir.0, &away.0);
    let key = b"a KEY0123 \xff";
    fs::create_dir_all(repo.join("docs")).expect("a folder");
    fs::create_dir_all(repo.join("target")).expect("a folder");
    fs::write(outside.join("key"), key).expect("a file");
    for file in ["clean", "a page.md"] {
        fs::write(outside.join(file), "no key").expect("a file");
    }
    fs::write(repo.join(".gitignore"), "/target\n").expect("a file");
    fs::write(repo.join("clean.md"), "no key").expect("a file");
    for file in ["README.md", "docs/a page.md", "target/built", "untracked"] {
        fs::write(repo.join(file), key).expect("a file");
    }
    symlink(outside.join("key"), repo.join("link")).expect("a link");
    symlink(outside, repo.join("docs/folder")).expect("a link");
    git(repo, &["init", "--quiet"]);
    let tracked = [".gitignore", "README.md", "clean.md", "docs", "link"];
    git(repo, &[&["add"], &tracked[..]].concat());

    let look = |when: &str| {
        let files = tracked_files(repo);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        let want = [".gitignore", "README.md", "clean.md", "docs/a page.md"];
        assert_eq!(paths, want, "{when}");
        let found = key_shaped(repo, &files, &rules).expect("every file is read");
        assert_eq!(found, ["README.md", "docs/a page.md"], "{when}");
    };
    look("as added");

    for (file, to) in [("README.md", "clean"), ("clean.md", "key")] {
        fs::remove_file(repo.join(file)).expect("the file");
        symlink(outside.join(to), repo.join(file)).expect("a link");
    }
    look("a tracked file is now a link out of the checkout");

    fs::remove_dir_all(repo.join("docs")).expect("the folder");
    symlink(outside, repo.join("docs")).expect("a link");
    look("a tracked folder is now a link out of the checkout");

    let lost = Tracked {
        blob: "0".repeat(40),
        path: "lost.md".into(),
    };
    let unread = key_shaped(repo, &[lost], &rules).expect_err("no such blob");
    assert!(unread.starts_with("lost.md is not read: "), "{unread}");
}

fn run_checked_again(s: &CheckedAgainSeed) {
    use account_flow::State;
    let mut seen = 0;
    for entry in Catalog::built_in_ref().iter() {
        let record = &entry.provider;
        if record.status.is_none() {
            continue;
        }
        seen += 1;
        for state in [State::SignedIn, State::SignedOut, State::AtLimit] {
            for drift in [None, Some(Drift::Drifted)] {
                let account = Account {
                    checked_at: Some(s.checked_at),
                    drift,
                    flow: Some(shed_proto::flow::Flow {
                        state,
                        since: s.checked_at,
                        row: "A1".into(),
                        stuck: None,
                    }),
                    ..Account::default()
                };
                let who = format!("{} {state:?} {drift:?}", record.agent);
                assert!(!stale(record, &account, s.checked_at), "{who}: at once");
                let by = s.checked_at + s.within;
                assert!(stale(record, &account, by), "{who}: never checked again");
            }
        }
    }
    assert!(seen > 1, "{seen} providers have a status command");
}

fn run_limit_quoted(s: &LimitQuotedSeed) {
    let mut seen = 0;
    for entry in Catalog::built_in_ref().iter() {
        let record = &entry.provider;
        for message in &record.limit {
            seen += 1;
            let whole = !message.starts_with("hit ");
            let lines: Vec<String> = if whole {
                vec![message.clone()]
            } else {
                s.leads.iter().map(|l| format!("{l}{message}")).collect()
            };
            for line in &lines {
                let is_limit = |form: &String| {
                    let text = form.replace("{}", line);
                    (record.limit_reply(&text, 0).is_some(), text)
                };
                for (limit, text) in s.real.iter().map(is_limit) {
                    assert!(limit, "{}: missed {text:?}", record.agent);
                }
                for (limit, text) in s.quoted.iter().map(is_limit) {
                    assert!(!limit, "{}: only quoted in {text:?}", record.agent);
                }
            }
        }
    }
    assert!(seen > 1, "{seen} limit messages in the records");
}

fn run_world(bug: u64, s: &WorldSeed) {
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shed/tests/it/world.rs");
    assert!(runner.is_file(), "bug {bug}: shed-cli's tests play a world");
    assert!(!s.world.is_empty(), "bug {bug}: no world");
}

async fn execute_seed(path: &Path) -> u64 {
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
        SeedCase::FlowSchedule(s) => run_flow_schedule(s),
        SeedCase::CacheShare(s) => run_cache_share(s),
        SeedCase::CostSum(s) => run_cost_sum(s),
        SeedCase::LoginDrift(s) => run_login_drift(s).await,
        SeedCase::StaleLock(s) => run_stale_lock(s),
        SeedCase::WireFields(s) => run_wire_fields(s),
        SeedCase::ProcessTree(s) => run_process_tree(s),
        SeedCase::World(s) => run_world(seed.bug, s),
        SeedCase::FoldedLetters(s) => run_folded_letters(s),
        SeedCase::ScriptReads(s) => run_script_reads(s),
        SeedCase::KeyLiterals(s) => run_key_literals(s),
        SeedCase::CheckedAgain(s) => run_checked_again(s),
        SeedCase::LimitQuoted(s) => run_limit_quoted(s),
    }
    seed.bug
}

#[tokio::test]
async fn deterministic_bug_seed_corpus_runs_every_seed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/seeds");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("seeds dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "seed corpus must not be empty");
    let mut bugs = Vec::new();
    for path in &paths {
        bugs.push(execute_seed(path).await);
    }
    bugs.sort_unstable();
    assert_eq!(
        bugs,
        [
            90, 116, 125, 195, 241, 295, 301, 308, 385, 395, 403, 405, 408, 486, 487, 504, 740,
            759, 763, 767, 781, 806, 811, 817, 822, 830, 836, 837, 838, 842, 844, 852, 860, 867,
            869, 876, 883, 894, 910, 917, 929, 931, 933, 961
        ]
    );
}
