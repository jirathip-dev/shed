use shed_proto_machine::{GrepParams, GrepResult};
use shed_search::{Error, LIMITS, Limit, Limits, Over, grep};

use crate::support::{Temp, params};

const WORDS: [&str; 9] = ["wait", "Wait", "WAIT", "waits", "_", "é", " ", "go", "a.b"];

fn run(p: &GrepParams) -> GrepResult {
    let limits = Limits {
        matches: 100_000,
        ..LIMITS
    };
    grep(p, &limits, &|| false).unwrap()
}

fn hits(r: &GrepResult) -> Vec<usize> {
    let groups = r.files.iter().flat_map(|f| &f.groups);
    let mut all: Vec<_> = groups.flat_map(|g| g.lines.iter().map(|l| l.n)).collect();
    all.sort_unstable();
    all
}

fn pages() -> Vec<String> {
    let mut state = 839u64;
    let mut roll = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(state >> 33).unwrap() % n
    };
    (0..60)
        .map(|_| {
            let rows = roll(12);
            let row = |roll: &mut dyn FnMut(usize) -> usize| {
                let words = roll(6);
                (0..words)
                    .map(|_| WORDS[roll(WORDS.len())])
                    .collect::<String>()
            };
            let mut page = String::new();
            for _ in 0..rows {
                page.push_str(&row(&mut roll));
                page.push_str(["\n", "\r\n", "\n\n"][roll(3)]);
            }
            page.push_str(&row(&mut roll));
            page
        })
        .collect()
}

fn holds(line: &str, needle: &str, fold: bool, word: bool) -> bool {
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let same = |part: &str| part == needle || (fold && part.eq_ignore_ascii_case(needle));
    line.char_indices().any(|(at, _)| {
        let end = at + needle.len();
        let edges = is_word(line[..at].chars().next_back()) != is_word(needle.chars().next())
            && is_word(needle.chars().next_back())
                != line
                    .get(end..)
                    .is_some_and(|rest| is_word(rest.chars().next()));
        line.get(at..end).is_some_and(same) && (!word || edges)
    })
}

#[test]
fn grep_finds_the_lines_a_plain_scan_of_each_line_finds() {
    let tmp = Temp::new("oracle-scan");
    for (i, page) in pages().iter().enumerate() {
        tmp.put(&format!("{i}/page.txt"), page);
        let root = tmp.0.join(i.to_string());
        for (fold, word) in [(false, false), (true, false), (false, true), (true, true)] {
            let flags = |pattern: &str, fixed| GrepParams {
                ignore_case: fold,
                word,
                fixed,
                ..params(&root, pattern)
            };
            let want = |needles: &[&str]| -> Vec<usize> {
                let any = |l: &str| needles.iter().any(|n| holds(l, n, fold, word));
                let rows = page.lines().enumerate();
                rows.filter(|(_, l)| any(l)).map(|(n, _)| n + 1).collect()
            };
            let seen = format!("fold {fold} word {word} in {page:?}");
            for needle in ["wait", "a.b", "go", "o"] {
                assert_eq!(
                    hits(&run(&flags(needle, true))),
                    want(&[needle]),
                    "{needle} {seen}"
                );
            }
            let either = run(&flags("wait|go", false));
            assert_eq!(hits(&either), want(&["wait", "go"]), "wait|go {seen}");
            let class = run(&flags("[g]o", false));
            assert_eq!(hits(&class), want(&["go"]), "[g]o {seen}");
        }
    }
}

#[test]
fn a_long_file_asks_the_clock_as_it_goes() {
    let tmp = Temp::new("oracle-clock");
    tmp.put("a.txt", "go wait\n".repeat(5_000));
    for pattern in ["wait", "wait|go", "[g]o"] {
        let asked = std::cell::Cell::new(0);
        let after = |calls: usize| {
            asked.set(0);
            let expired = || {
                asked.set(asked.get() + 1);
                asked.get() > calls
            };
            let limits = Limits {
                matches: 100_000,
                ..LIMITS
            };
            grep(&params(&tmp.0, pattern), &limits, &expired)
        };
        assert_eq!(after(usize::MAX).unwrap().matches, 5_000, "{pattern}");
        let calls = asked.get();
        assert!((4..100).contains(&calls), "{pattern}: {calls}");
        let stopped = Err(Error::Limit(Over {
            limit: Limit::Deadline,
            max: 10,
            at: "a.txt".into(),
        }));
        assert_eq!(after(calls - 1), stopped, "{pattern}");
    }
}

fn hides(rule: &str, name: &str) -> bool {
    let tmp = Temp::new(&format!("oracle-rules-{:?}", std::thread::current().id()));
    tmp.put(".git/HEAD", "ref: refs/heads/main\n");
    tmp.put(".gitignore", format!("{rule}\n"));
    tmp.put(name, "needle\n");
    let hidden = GrepParams {
        hidden: true,
        ..params(&tmp.0, "needle")
    };
    run(&hidden).matches == 0
}

#[test]
fn a_set_reads_a_non_ascii_name_by_byte_as_git_does() {
    assert!(!hides("caf[!é]", "cafü") && !hides("caf[!é]", "café"));
    assert!(!hides("[]é]x", "éx") && !hides("[]é]x", "üx"));
}

#[test]
fn an_ignore_rule_hides_the_names_git_would() {
    for (rule, name, hidden) in [
        ("*.log", "a.log", true),
        ("*.log", ".log.txt", false),
        ("*_test.rs", "a_test.rs", true),
        ("*_test.rs", "a_test.rsx", false),
        ("*a*b", "xaxbxb", true),
        ("*a*b", "xbxa", false),
        ("a*", "a", true),
        ("a**", "ab", true),
        ("a?", "a", false),
        ("a?", "abc", false),
        ("[ab]x", "ax", true),
        ("[ab]x", "cx", false),
        ("[a-c]x", "cx", true),
        ("[a-c]x", "dx", false),
        ("[!ab]x", "cx", true),
        ("[^ab]x", "ax", false),
        ("[]a]x", "]x", true),
        ("[a-]x", "-x", true),
        ("*[0-9]", "v12", true),
        ("*[0-9]", "v12a", false),
        ("a\\?b*", "a?bc", true),
        ("a\\?b*", "axbc", false),
        ("d/*.txt", "d/a.txt", true),
        ("d/*.txt", "d/e/a.txt", false),
        ("d/*/a.txt", "d/a.txt", false),
        ("d/**/a.txt", "d/e/f/a.txt", true),
        ("d/**/e/*.txt", "d/e/x/e/a.txt", true),
        ("d/**/e/*.txt", "d/x/a.txt", false),
        ("/a.txt", "a.txt", true),
        ("/a.txt", "d/a.txt", false),
        ("é*", "éa", true),
        ("*é", "aéé", true),
        ("*é", "aée", false),
        ("caf[é-ü]*", "cafés", true),
        ("caf[!é]", "café", false),
        ("[é-]x", "-x", true),
        ("é\\?", "é?", true),
        ("é\\*?", "é*b", true),
        ("é?", "é", false),
        ("?.rs", "a.rs", true),
        ("?.rs", "é.rs", false),
        ("??.rs", "é.rs", true),
        ("*.o", "a/b/c.o", true),
        ("*.o", "c.oo", false),
        ("/build", "build/x", true),
        ("/build", "src/build/x", false),
        ("build/", "src/build/x", true),
        ("build/", "build", false),
        ("doc/frotz", "doc/frotz/x", true),
        ("doc/frotz", "a/doc/frotz/x", false),
        ("**/foo", "a/b/foo", true),
        ("**/foo", "foo", true),
        ("abc/**", "abc/x/y", true),
        ("abc/**", "abc", false),
        ("a/**/b", "a/b", true),
        ("a/**/b", "a/x/y/b", true),
        ("a/**/**/**/b", "a/x/y/b", true),
        ("a/**/**/**/b", "a/x/y/c", false),
        ("\\#hash", "#hash", true),
        ("# comment", "# comment", false),
        ("\\!bang", "!bang", true),
        ("x\\*", "x*", true),
        ("x\\*", "xy", false),
        ("foo   ", "foo", true),
        ("foo\\ ", "foo ", true),
        ("foo\\ ", "foo", false),
        ("café", "a/café", true),
        ("*.{js,map}", "a.js", false),
        ("*.{js,map}", "a.{js,map}", true),
        ("{a}", "a", false),
        ("{a}", "{a}", true),
        ("{{cookiecutter.x}}/", "{{cookiecutter.x}}/a", true),
        ("foo{", "foo{", true),
        ("*.tmp}", "x.tmp}", true),
        ("foo\\{", "foo{", true),
        ("\\\\{a}", "\\{a}", true),
        ("[{]a", "{a", true),
        ("[{]a", "\\a", false),
        ("[!{]a", "{a", false),
        ("[]{]a", "]a", true),
        ("[]{]a", "{a", true),
        ("[a-{]x", "bx", true),
        ("[[:alpha:]{]x", "{x", true),
        ("[[:alpha:]{]x", "\\x", false),
        ("a\\/", "a/x", false),
        ("a\\\\/", "a\\/x", true),
    ] {
        assert_eq!(hides(rule, name), hidden, "{rule} on {name}");
    }
}

#[test]
fn a_stopped_query_names_its_limit_and_how_to_ask_for_less() {
    for (limit, name) in [
        (Limit::Files, "files"),
        (Limit::Matches, "matches"),
        (Limit::Bytes, "bytes"),
        (Limit::Deadline, "deadline"),
    ] {
        let at = "a.rs".to_owned();
        let shown = Error::Limit(Over { limit, max: 7, at }).to_string();
        let less = "narrow the path, add a glob, or ask for a count";
        assert_eq!(shown, format!("{name} over 7 at a.rs; {less}"));
    }
    assert_eq!(Error::Query("why".into()).to_string(), "why");
    assert_eq!(Error::Io("gone".into()).to_string(), "gone");
}
