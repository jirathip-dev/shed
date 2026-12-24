use std::cell::Cell;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use serde_json::Value;
use shed_proto_machine::{FindParams, GrepParams, GrepResult};
use shed_search::{Error, LIMITS, Limit, Limits, Over, find, grep, text};

use crate::support::{Temp, params};

fn run(p: &GrepParams) -> GrepResult {
    grep(p, &LIMITS, &|| false).unwrap()
}

fn paths(r: &GrepResult) -> Vec<&str> {
    r.files.iter().map(|f| f.path.as_str()).collect()
}

fn samples(name: &str) -> Temp {
    let tmp = Temp::new(name);
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    for entry in fs::read_dir(&golden).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if let Some(name) = name.strip_suffix(".in") {
            tmp.put(name, fs::read(&path).unwrap());
        }
    }
    tmp
}

fn golden(name: &str) -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    fs::read_to_string(dir.join(name)).unwrap()
}

#[test]
fn the_grep_goldens_hold() {
    let tmp = samples("grep-samples");
    let p = GrepParams {
        word: true,
        ..params(&tmp.0, "retries")
    };
    assert_eq!(text::grep(&run(&p)), golden("grep-retries.txt"));
    let one = GrepParams {
        root: tmp.0.join("sample.rs"),
        ..p
    };
    let want: Value = serde_json::from_str(&golden("grep-retries-rs.json")).unwrap();
    assert_eq!(serde_json::to_value(run(&one)).unwrap(), want);
}

#[test]
fn the_find_golden_holds() {
    let tmp = samples("grep-find-samples");
    let p = FindParams {
        root: tmp.0.clone(),
        query: "Queue retries queue".into(),
        top: Some(3),
        ..FindParams::default()
    };
    let r = find(&p, &LIMITS, &|| false).unwrap();
    assert_eq!(text::find(&r), golden("find-queue-retries.txt"));
    assert!(r.files.windows(2).all(|w| w[0].score >= w[1].score));
}

#[test]
fn find_ranks_names_paths_and_tests_and_says_why() {
    let tmp = Temp::new("grep-find");
    tmp.put("lane/cap.rs", b"fn cap() {}\n")
        .put("lane/tests/cap_test.rs", b"fn cap() {}\n")
        .put("src/caplimit.rs", b"x\n")
        .put("src/other.rs", b"nothing here\n");
    let p = |query: &str, top| FindParams {
        root: tmp.0.clone(),
        query: query.into(),
        top,
        ..FindParams::default()
    };
    let r = find(&p("cap lane", None), &LIMITS, &|| false).unwrap();
    let why: Vec<(&str, u32, Vec<&str>)> = r
        .files
        .iter()
        .map(|f| {
            (
                f.path.as_str(),
                f.score,
                f.why.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        why,
        [
            (
                "lane/cap.rs",
                138,
                vec!["name is cap", "path has lane", "lines: cap 1"]
            ),
            (
                "lane/tests/cap_test.rs",
                53,
                vec!["name has cap", "path has lane", "lines: cap 1", "a test"]
            ),
            ("src/caplimit.rs", 24, vec!["name has cap"]),
        ]
    );
    assert_eq!((r.total, r.searched), (3, 4));
    assert_eq!(r.files[0].symbols[0].name, "cap");
    let one = find(&p("cap", Some(1)), &LIMITS, &|| false).unwrap();
    assert_eq!((one.files.len(), one.total), (1, 3));
    let all = find(&p("cap", Some(500)), &LIMITS, &|| false).unwrap();
    assert_eq!(all.files.len(), 3);
    let empty = find(&p("  ", None), &LIMITS, &|| false);
    assert!(matches!(empty, Err(Error::Query(_))), "{empty:?}");
}

#[test]
fn the_walk_keeps_to_the_ignore_rules_in_name_order() {
    let tmp = Temp::new("grep-walk");
    tmp.put("store/info/exclude", b"excluded.txt\n")
        .put("store/worktrees/wt/commondir", b"../..\n")
        .put("wt/.git", b"gitdir: ../store/worktrees/wt\n")
        .put("wt/.gitignore", b"*.log\n!keep.log\nbuilt/\n")
        .put("wt/z.txt", b"needle\n")
        .put("wt/a.txt", b"needle\n")
        .put("wt/b.log", b"needle\n")
        .put("wt/keep.log", b"needle\n")
        .put("wt/excluded.txt", b"needle\n")
        .put("wt/built/x.txt", b"needle\n")
        .put("wt/built/.gitignore", b"!x.txt\n")
        .put("wt/sub/.gitignore", b"deep.txt\n")
        .put("wt/sub/deep.txt", b"needle\n")
        .put("wt/sub/c.log", b"needle\n")
        .put("wt/sub/m.txt", b"needle\r\nno\n")
        .put("wt/.hidden", b"needle\n")
        .put("wt/bin.dat", b"needle\0\n");
    let wt = tmp.0.join("wt");
    symlink(wt.join("a.txt"), wt.join("link.txt")).unwrap();
    symlink(&wt, wt.join("loop")).unwrap();

    let all = run(&params(&wt, "needle"));
    assert_eq!(paths(&all), ["a.txt", "keep.log", "sub/m.txt", "z.txt"]);
    assert_eq!((all.searched, all.matches), (5, 4));
    assert_eq!(all.files[2].groups[0].lines[0].text, "needle");
    let hidden = run(&GrepParams {
        hidden: true,
        ..params(&wt, "needle")
    });
    assert_eq!(paths(&hidden)[0], ".hidden");
    assert_eq!(paths(&run(&params(&wt.join("sub"), "needle"))), ["m.txt"]);
    let globbed = run(&GrepParams {
        glob: vec!["*.txt".into(), "!sub/".into()],
        ..params(&wt, "needle")
    });
    assert_eq!(paths(&globbed), ["a.txt", "z.txt"]);
    let missing = grep(&params(&tmp.0.join("gone"), "x"), &LIMITS, &|| false);
    assert!(matches!(missing, Err(Error::Io(why)) if why.contains("gone")));
    let bad = grep(&params(&wt, "a(?=b)"), &LIMITS, &|| false);
    assert!(matches!(bad, Err(Error::Query(why)) if why.contains("look-around")));
    let glob = vec!["[z-a]".to_owned()];
    let bad = GrepParams {
        glob,
        ..params(&wt, "needle")
    };
    let bad = grep(&bad, &LIMITS, &|| false);
    assert!(matches!(bad, Err(Error::Query(why)) if why.contains("bad glob")));
    assert!(matches!(
        grep(&params(&wt, ""), &LIMITS, &|| false),
        Err(Error::Query(_))
    ));
}

#[test]
fn flags_and_counts_shape_the_answer() {
    let tmp = Temp::new("grep-flags");
    tmp.put("a.rs", b"fn wait() {}\nfn waits() {}\nWAIT\nx.y\n");
    let lines = |p: GrepParams| -> Vec<usize> {
        let r = run(&p);
        let groups = r.files.iter().flat_map(|f| &f.groups);
        groups.flat_map(|g| g.lines.iter().map(|l| l.n)).collect()
    };
    let p = params(&tmp.0, "wait");
    assert_eq!(lines(p.clone()), [1, 2]);
    assert_eq!(
        lines(GrepParams {
            word: true,
            ..p.clone()
        }),
        [1]
    );
    let any = GrepParams {
        ignore_case: true,
        ..p.clone()
    };
    assert_eq!(lines(any.clone()), [1, 2, 3]);
    assert_eq!(lines(GrepParams { word: true, ..any }), [1, 3]);
    assert_eq!(lines(params(&tmp.0, "x.y")), [4]);
    assert_eq!(
        lines(GrepParams {
            fixed: true,
            ..params(&tmp.0, "x.")
        }),
        [4]
    );
    assert_eq!(lines(params(&tmp.0, "^fn \\w+s\\(")), [2]);
    let counted = run(&GrepParams { count: true, ..p });
    assert_eq!((counted.matches, counted.files[0].count), (2, 2));
    assert!(counted.files[0].groups.is_empty());
    assert_eq!(
        text::grep(&counted),
        "a.rs: 2\n2 matches in 1 file, 1 file searched\n"
    );
}

#[test]
fn a_long_matched_line_comes_back_clipped_with_its_length() {
    let tmp = Temp::new("grep-clip");
    let long = format!("{}é needle {}", "a".repeat(4095), "b".repeat(900));
    tmp.put("long.txt", format!("short needle\n{long}\n").as_bytes());
    let r = run(&params(&tmp.0, "needle"));
    let lines = &r.files[0].groups[0].lines;
    assert_eq!((lines[0].clipped, lines[0].length), (false, None));
    assert_eq!(
        (lines[1].clipped, lines[1].length),
        (true, Some(long.len()))
    );
    assert_eq!(lines[1].text, "a".repeat(4095));
    let json = serde_json::to_value(&r).unwrap();
    let rows = &json["files"][0]["groups"][0]["lines"];
    assert_eq!(rows[0], serde_json::json!({"n": 1, "text": "short needle"}));
    assert_eq!(
        (rows[1]["clipped"].as_bool(), rows[1]["length"].as_u64()),
        (Some(true), Some(5005))
    );
    let shown = text::grep(&r);
    assert!(
        shown.contains(&format!("    2: {} … (5005 bytes)\n", "a".repeat(4095))),
        "{shown}"
    );
}

#[test]
fn each_limit_stops_the_query_and_names_itself() {
    let tmp = Temp::new("grep-limits");
    tmp.put("a.txt", b"x\nx\n")
        .put("b.txt", b"x\n")
        .put("c.txt", b"x\n");
    let p = params(&tmp.0, "x");
    let small = |f: fn(&mut Limits)| {
        let mut limits = LIMITS;
        f(&mut limits);
        grep(&p, &limits, &|| false)
    };
    let over = |limit, max, at: &str| {
        Err(Error::Limit(Over {
            limit,
            max,
            at: at.into(),
        }))
    };
    assert_eq!(small(|l| l.files = 3).unwrap().matches, 4);
    assert_eq!(small(|l| l.files = 2), over(Limit::Files, 2, "c.txt"));
    assert_eq!(small(|l| l.matches = 4).unwrap().matches, 4);
    assert_eq!(small(|l| l.matches = 2), over(Limit::Matches, 2, "b.txt"));
    assert_eq!(small(|l| l.bytes = 8).unwrap().searched, 3);
    assert_eq!(small(|l| l.bytes = 7), over(Limit::Bytes, 7, "c.txt"));
    let calls = Cell::new(0);
    let third = || {
        calls.set(calls.get() + 1);
        calls.get() >= 3
    };
    assert_eq!(
        grep(&p, &LIMITS, &third),
        over(Limit::Deadline, 10, "b.txt")
    );
    let shown = small(|l| l.matches = 2).unwrap_err().to_string();
    assert_eq!(
        shown,
        "matches over 2 at b.txt; narrow the path, add a glob, or ask for a count"
    );
    let counted = GrepParams {
        count: true,
        ..p.clone()
    };
    let mut limits = LIMITS;
    limits.matches = 3;
    assert_eq!(grep(&counted, &limits, &|| false).unwrap().matches, 4);
}

#[test]
fn globs_support_dir_only_and_negated_reinclusion() {
    let tmp = Temp::new("grep-globs-dir");
    tmp.put("Cargo.toml", b"needle\n")
        .put("src/a.rs", b"needle\n")
        .put("src/sub/b.rs", b"needle\n")
        .put("src/gen/c.rs", b"needle\n")
        .put("tests/t.rs", b"needle\n")
        .put("tests/keep.rs", b"needle\n");
    let with_globs = |globs: &[&str]| {
        let p = GrepParams {
            glob: globs.iter().map(|&g| g.to_owned()).collect(),
            ..params(&tmp.0, "needle")
        };
        paths(&run(&p))
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        with_globs(&["src/"]),
        ["src/a.rs", "src/gen/c.rs", "src/sub/b.rs"]
    );
    assert_eq!(
        with_globs(&["src/", "!src/gen/"]),
        ["src/a.rs", "src/sub/b.rs"]
    );
    assert_eq!(
        with_globs(&["*.rs", "!tests/", "tests/keep.rs"]),
        ["src/a.rs", "src/gen/c.rs", "src/sub/b.rs", "tests/keep.rs"]
    );
    assert_eq!(
        with_globs(&["!tests/", "tests/"]),
        ["tests/keep.rs", "tests/t.rs"]
    );
}

#[test]
fn a_glob_with_no_rule_in_it_is_ignored_and_a_brace_is_plain() {
    let tmp = Temp::new("grep-globs-empty");
    for name in ["#x", "a.rs", "b.txt", "c.{rs,txt}"] {
        tmp.put(name, b"needle\n");
    }
    for (globs, want) in [
        (&[""][..], &["#x", "a.rs", "b.txt", "c.{rs,txt}"][..]),
        (&["#x"], &["#x", "a.rs", "b.txt", "c.{rs,txt}"]),
        (&["/"], &["#x", "a.rs", "b.txt", "c.{rs,txt}"]),
        (&["!", " ", "!/"], &["#x", "a.rs", "b.txt", "c.{rs,txt}"]),
        (&["", "*.rs"], &["a.rs"]),
        (&["*.rs", ""], &["a.rs"]),
        (&["*.rs\n*.txt\n"], &["a.rs", "b.txt"]),
        (&["!#x"], &["a.rs", "b.txt", "c.{rs,txt}"]),
        (&["*.{rs,txt}"], &["c.{rs,txt}"]),
        (&["!*.{rs,txt}"], &["#x", "a.rs", "b.txt"]),
    ] {
        let found = run(&GrepParams {
            glob: globs.iter().map(|&g| g.to_owned()).collect(),
            ..params(&tmp.0, "needle")
        });
        assert_eq!(paths(&found), want, "{globs:?}");
    }
}

#[test]
fn parallel_walk_preserves_order_limits_and_skips_binary() {
    let tmp = Temp::new("grep-parallel");
    let mut bin = vec![b'x'; 24 * 1024];
    bin[100] = 0;
    tmp.put("bin.dat", &bin);
    let mut want = Vec::new();
    for i in 0..40 {
        let name = format!("f{i:02}.rs");
        tmp.put(&name, b"fn target() {}\n");
        want.push(name);
    }
    let p = params(&tmp.0, "target");
    let r = run(&p);
    assert_eq!(r.searched, 41);
    assert_eq!(r.matches, 40);
    assert_eq!(
        paths(&r),
        want.iter().map(String::as_str).collect::<Vec<_>>()
    );

    let mut file_lim = LIMITS;
    file_lim.files = 25;
    assert_eq!(
        grep(&p, &file_lim, &|| false),
        Err(Error::Limit(Over {
            limit: Limit::Files,
            max: 25,
            at: "f24.rs".into(),
        }))
    );

    let mut match_lim = LIMITS;
    match_lim.matches = 20;
    assert_eq!(
        grep(&p, &match_lim, &|| false),
        Err(Error::Limit(Over {
            limit: Limit::Matches,
            max: 20,
            at: "f20.rs".into(),
        }))
    );

    let fp = FindParams {
        root: tmp.0.clone(),
        query: "target".into(),
        top: Some(50),
        ..FindParams::default()
    };
    let fr = find(&fp, &LIMITS, &|| false).unwrap();
    assert_eq!((fr.searched, fr.total, fr.files.len()), (41, 40, 40));
}

#[test]
fn fixed_word_fast_path_checks_all_occurrences_on_a_line() {
    let tmp = Temp::new("grep-fixed-word");
    tmp.put(
        "a.txt",
        b"waits wait\nwait_x _wait\nwait_x wait\nWAIT\nre_wait\n",
    );
    let lines = |ignore_case| -> Vec<usize> {
        let p = GrepParams {
            fixed: true,
            word: true,
            ignore_case,
            ..params(&tmp.0, "wait")
        };
        run(&p)
            .files
            .iter()
            .flat_map(|f| &f.groups)
            .flat_map(|g| g.lines.iter().map(|l| l.n))
            .collect()
    };
    assert_eq!(lines(false), [1, 3]);
    assert_eq!(lines(true), [1, 3, 4]);
}

#[test]
fn lang_extensions_are_case_insensitive_and_outlines_scale() {
    use std::fmt::Write as _;

    use shed_proto_machine::Lang;
    use shed_search::lang;

    assert_eq!(lang::of("LIB.RS"), Lang::Rust);
    assert_eq!(lang::of("App.TSX"), Lang::Typescript);
    assert_eq!(lang::of("Index.MJS"), Lang::Javascript);
    assert_eq!(lang::of("Tool.PY"), Lang::Python);
    assert_eq!(lang::of("README.MD"), Lang::Markdown);
    assert_eq!(lang::of("Cargo.TOML"), Lang::Toml);

    let mut ts = String::from("class Big {\n");
    for i in 0..500 {
        writeln!(ts, "  m{i}() {{\n    return {i};\n  }}").ok();
    }
    ts.push_str("}\n");
    assert_eq!(lang::outline(Lang::Typescript, &ts).len(), 501);

    let mut md = String::new();
    for i in 0..500 {
        writeln!(md, "## Heading {i}\nbody {i}\n").ok();
    }
    assert_eq!(lang::outline(Lang::Markdown, &md).len(), 500);
}

#[test]
fn grep_groups_interleaved_nested_scopes() {
    let tmp = Temp::new("grep-nested-groups");
    tmp.put(
        "lib.rs",
        b"impl Foo {\n    foo!(hit);\n    fn bar() {\n        let x = hit;\n    }\n    bar!(hit);\n}\n",
    );
    let r = run(&params(&tmp.0, "hit"));
    assert_eq!(r.files.len(), 1);
    let groups = &r.files[0].groups;
    assert_eq!(groups.len(), 2);
    assert_eq!(
        groups[0].lines.iter().map(|l| l.n).collect::<Vec<_>>(),
        [2, 6]
    );
    assert_eq!(groups[1].lines.iter().map(|l| l.n).collect::<Vec<_>>(), [4]);
}

#[test]
fn a_folded_query_finds_the_wide_letters_that_fold_to_it() {
    let tmp = Temp::new("grep-fold");
    tmp.put("a.txt", "300 \u{212a}\nſet\nCAFÉ\nplain\n");
    let line = |pattern: &str, fixed| {
        let p = GrepParams {
            ignore_case: true,
            fixed,
            ..params(&tmp.0, pattern)
        };
        let r = run(&p);
        r.files.first().map(|f| f.groups[0].lines[0].n)
    };
    for fixed in [true, false] {
        assert_eq!(line("k", fixed), Some(1));
        assert_eq!(line("set", fixed), Some(2));
        assert_eq!(line("café", fixed), Some(3));
        assert_eq!(line("none", fixed), None);
    }
}

#[test]
fn a_matched_line_may_hold_broken_utf8_before_a_needle() {
    let tmp = Temp::new("grep-raw");
    tmp.put("a.txt", b"\xff needle\nno\nneedle \xfe\n");
    let r = run(&params(&tmp.0, "needle"));
    let lines: Vec<_> = r.files[0].groups.iter().flat_map(|g| &g.lines).collect();
    assert_eq!(lines.iter().map(|l| l.n).collect::<Vec<_>>(), [1, 3]);
    assert_eq!(lines[0].text, "\u{fffd} needle");
}

#[test]
fn the_deepest_ignore_file_with_a_say_wins() {
    let tmp = Temp::new("grep-deepest");
    tmp.put(".git/info/exclude", "*.tmp\n/top.txt\n")
        .put(".gitignore", "*.log\n!kept.tmp\n/only.txt\n.env\n!.env\n")
        .put("sub/.gitignore", "!*.log\n/x.txt\n");
    for name in [
        "a.log",
        "sub/a.log",
        "b.tmp",
        "kept.tmp",
        "top.txt",
        "sub/top.txt",
        "only.txt",
        "sub/only.txt",
        "sub/x.txt",
        "sub/deep/x.txt",
        ".env",
    ] {
        tmp.put(name, "needle\n");
    }
    let kept = [
        "kept.tmp",
        "sub/a.log",
        "sub/deep/x.txt",
        "sub/only.txt",
        "sub/top.txt",
    ];
    assert_eq!(paths(&run(&params(&tmp.0, "needle"))), kept);
    let below = run(&params(&tmp.0.join("sub"), "needle"));
    assert_eq!(
        paths(&below),
        ["a.log", "deep/x.txt", "only.txt", "top.txt"]
    );
}
