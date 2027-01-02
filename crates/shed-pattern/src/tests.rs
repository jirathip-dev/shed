use super::{Finder, Flags, Pattern};
use std::sync::mpsc;
use std::time::Duration;

fn m(re: &str, text: &str) -> bool {
    Pattern::new(re).expect("valid pattern").is_match(text)
}

#[test]
fn matches_the_supported_subset() {
    assert!(m("ok", "all ok here"));
    assert!(!m("^ok", "all ok"));
    assert!(m("^ok \\d+ tests$", "ok 12 tests"));
    assert!(!m("^ok \\d+ tests$", "ok 12 tests!"));
    assert!(m("a.c", "abc") && !m("a.c", "ac"));
    assert!(m("colou?r", "color") && m("colou?r", "colour"));
    assert!(m("x*y", "y") && m("^\\$ $", "$ "));
    assert!(m("[a-c]+[^0-9]$", "zzbcax"));
    assert!(!m("[a-c]+[^0-9]$", "bca1"));
    assert!(m("[-a]", "-") && m("[a-]", "-") && m("\\[x\\]", "[x]"));
    assert!(m("", "anything"));
}

#[test]
fn rejects_broken_patterns() {
    for re in ["*a", "a\\", "[ab", "a{", "a{x}", "\\0"] {
        assert!(Pattern::new(re).is_err(), "{re}");
    }
}

#[test]
fn matches_the_new_constructs() {
    assert!(m("TODO|FIXME|HACK", "a FIXME here") && !m("TODO|FIXME", "done"));
    assert!(m("Method::(Exec|FileRead)\\b", "Method::FileRead)"));
    assert!(!m("Method::(Exec|FileRead)\\b", "Method::FileReader"));
    assert!(m(
        "^\\s*pub (async )?fn [a-z_]+\\(&mut self",
        "    pub async fn go(&mut self)"
    ));
    assert!(m("(?:ab)+c", "xababc") && !m("^(?:ab)+c", "ac"));
    assert!(m("\\d{2,}\\.\\d+", "v10.2") && !m("\\d{2,}\\.\\d+", "v1.2"));
    assert!(m("^[0-9a-f]{4}$", "beef") && !m("^[0-9a-f]{4}$", "beefs"));
    assert!(m("^a{2,3}$", "aaa") && !m("^a{2,3}$", "aaaa") && m("^a{2}x{1,}", "aax"));
    assert!(m("[\\d_]+", "_") && m("\\D\\W\\S", "a b") && !m("\\bcat\\b", "concat"));
    assert!(m("a(b|^c)", "ab") && !m("a(b|^c)", "ac") && m("x$|^y", "yz"));
    assert!(m("a\\{", "a{") && m("a\\{x}", "a{x}") && m("a}", "a}"));
    assert!(m("a+?b", "aab") && m("(a*)*b", "b") && m("(|x)y", "y"));
}

#[test]
fn names_what_it_refuses() {
    for (re, why) in [
        ("(a)\\1", "backreferences are not supported"),
        ("a(?=b)", "look-around"),
        ("(?<=a)b", "look-around"),
        ("\\p{Nope}", "Unicode property not found"),
        ("[\\b]", "invalid escape sequence"),
        ("[z-a]", "invalid character class range"),
        ("a{1001}", "a count over 1000"),
        ("a{2,1001}", "a count over 1000"),
        ("(a{1000}){5}", "over 4000 steps"),
        ("\\p{L}{1000}", "exceeds size limit"),
        ("(a", "unclosed group"),
        ("a)", "unopened group"),
    ] {
        let err = Pattern::new(re).expect_err(re).to_string();
        assert!(err.contains(why) && !err.contains('\n'), "{re}: {err}");
    }
    let deep = format!("{}a{}", "(".repeat(101), ")".repeat(101));
    let err = Pattern::new(&deep).expect_err("too deep").to_string();
    assert!(err.contains("nested over 100"), "{err}");
}

#[test]
fn a_nested_count_returns_within_a_second() {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let text = format!("{}b", "a".repeat(10_000));
        let hit = Pattern::new("(a+)+$").map(|p| p.is_match(&text));
        tx.send(hit).ok();
    });
    let hit = rx.recv_timeout(Duration::from_secs(1));
    assert_eq!(hit, Ok(Ok(false)));
}

#[test]
fn needles_are_the_fixed_text_every_match_holds() {
    for (re, want) in [
        ("Pattern::new", &["Pattern::new"][..]),
        ("fn \\w+_limit", &["_limit"]),
        ("TODO|FIXME|HACK", &["TODO", "FIXME", "HACK"]),
        ("(TODO|FIXME)", &["TODO", "FIXME"]),
        ("Method::(Exec|FileRead)\\b", &["Method::"]),
        ("^\\s*pub (async )?fn [a-z_]+", &["pub "]),
        ("a(bc)d", &["abcd"]),
        ("TODO|\\d+", &[]),
        ("[0-9a-f]{40}", &[]),
        ("", &[]),
        ("^\\s*(TODO|FIXME)", &["TODO", "FIXME"]),
        ("(foo)+", &["foo"]),
        ("a{3}", &["aaa"]),
        ("x+y", &["xy"]),
        ("(foo|bar)+", &["foo", "bar"]),
    ] {
        let p = Pattern::new(re).expect("valid pattern");
        assert_eq!(p.needles(), want, "{re}");
    }
}

#[test]
fn flags_fold_case_bound_words_and_read_plain_text() {
    let m = |re: &str, ignore_case, word, fixed, text: &str| {
        let flags = Flags {
            ignore_case,
            word,
            fixed,
        };
        Pattern::with(re, flags).expect("valid").is_match(text)
    };
    assert!(m(
        "handover_refused",
        true,
        false,
        false,
        "HANDOVER_REFUSED"
    ));
    assert!(m("[a-c]x", true, false, false, "BX") && !m("[a-c]x", false, false, false, "BX"));
    assert!(m("wait", false, true, false, "a wait(") && !m("wait", false, true, false, "waits"));
    assert!(m("a(b", false, false, true, "xa(by") && !m("a.b", false, false, true, "axb"));
    let fixed = Flags {
        fixed: true,
        ..Flags::default()
    };
    let p = Pattern::with("a(b|c", fixed).expect("plain text");
    assert_eq!(p.needles(), ["a(b|c"]);
}

#[test]
fn supports_extended_escapes_and_class_ranges() {
    assert!(m("\\r\\f\\v\\x00", "\r\x0c\x0b\0"));
    assert!(m("\\x41\\x7a", "Az"));
    assert!(m("\\u00e9", "é"));
    assert!(m("\\Bcat\\B", "scatx") && !m("\\Bcat\\B", "catx") && !m("\\Bcat\\B", "scat"));
    assert!(m("\\B", "") && !m("\\b", ""));
    assert!(m("[\\D]", "a") && !m("[\\D]", "5"));
    assert!(m("[^\\D]", "5") && !m("[^\\D]", "a"));
    assert!(m("[\\W]", " ") && !m("[\\W]", "a"));
    assert!(m("[\\S]", "a") && !m("[\\S]", " "));
    assert!(m("[A-\\]]", "]") && m("[A-\\]]", "Z") && !m("[A-\\]]", "a"));
    assert!(m("[\\x20-\\x7e]+", "hello ~!"));
    assert!(m("[a-\\}]", "}") && m("[a-\\}]", "z"));
    let err = Pattern::new("[a-\\]]").expect_err("a-] out of order");
    assert!(err.to_string().contains("invalid character class range"));
    assert!(Pattern::new("\\xZZ").is_err());
    assert!(Pattern::new("\\u12").is_err());
}

#[test]
fn unicode_multi_char_case_fold_does_not_falsely_match() {
    let fold = Flags {
        ignore_case: true,
        ..Flags::default()
    };
    let cls = Pattern::with("[s]", fold).expect("valid");
    assert!(!cls.is_match("ß"));
    assert!(cls.is_match("s") && cls.is_match("S"));
    let neg = Pattern::with("[^s]", fold).expect("valid");
    assert!(neg.is_match("ß"));
    let ch = Pattern::with("s", fold).expect("valid");
    assert!(!ch.is_match("ß"));
    let umlaut = Pattern::with("[ä]", fold).expect("valid");
    assert!(umlaut.is_match("Ä") && umlaut.is_match("ä"));
}

#[test]
fn takes_the_regex_dialect() {
    assert!(m("(?i)todo", "TODO") && m("(?<n>a)(?P<m>b)", "ab") && m("a**", "aa"));
    assert!(m("[[:alpha:]]+\\p{L}", "aé") && m("^\\p{Thai}$", "ก"));
    assert!(m("(?-s)^a.b$", "a b") && !m("(?-s)a.b", "a\nb") && m("a.b", "a\nb"));
    assert!(m("(?m)^b$", "a\nb") && !m("^b$", "a\nb"));
}

#[test]
fn classes_and_word_edges_stay_ascii() {
    assert!(!m("\\d", "๑") && !m("\\w", "é") && !m("\\s", "\u{a0}"));
    assert!(m("^\\D\\W\\S$", "๑é\u{a0}") && !m("[\\w\\d]", "é"));
    assert!(m("\\bcaf\\b", "café") && !m("caf\\B", "café"));
    let fold = |re: &str, text| {
        let ignore_case = true;
        let flags = Flags {
            ignore_case,
            ..Flags::default()
        };
        Pattern::with(re, flags).expect("valid").is_match(text)
    };
    assert!(!fold("[\\W_]", "s") && !fold("\\W", "K") && fold("[^\\W_]", "S"));
}

#[test]
fn a_word_gap_beside_a_wide_character_does_not_hide_a_match() {
    assert!(m("(?:.|\\B){2}", "0ı_") && m("(?:\\B|.){2}", "aé_"));
}

#[test]
fn takes_patterns_up_to_the_limits() {
    assert!(Pattern::new("(?:a{1000}){3}b{999}").is_ok());
    assert!(Pattern::new("(?:a{1000}){3}b{1000}").is_err());
    let nest = |n: usize, open: &str, close: &str| {
        Pattern::new(&format!("{}a{}", open.repeat(n), close.repeat(n)))
    };
    assert!(nest(100, "(b", ")").is_ok_and(|p| p.is_match(&format!("{}a", "b".repeat(100)))));
    assert!(nest(30, "(", "x*|b)*").is_ok_and(|p| p.is_match("a")));
    for (n, open, close) in [(100, "(", "x*|b)*"), (300, "[b", "]"), (300, "", "*")] {
        assert!(nest(n, open, close).is_err(), "{n} {open} {close}");
    }
}

#[test]
fn a_finder_reads_plain_text_in_raw_bytes() {
    let texts = ["a.b".to_owned(), "k".to_owned()];
    let find = |fold, hay: &[u8], from| Finder::new(&texts, fold)?.find(hay, from);
    assert_eq!(find(false, b"\xffaxb a.b k", 0), Some(5..8));
    assert_eq!(find(false, b"\xffaxb a.b k", 6), Some(9..10));
    assert_eq!(find(false, b"A.B K", 0), None);
    assert_eq!(find(true, b"A.B K", 0), Some(0..3));
    assert_eq!(find(true, "\u{212a}".as_bytes(), 0), Some(0..3));
    assert_eq!(find(true, b"k", 2), None);
    assert!(Finder::new(&[], false).is_none());
}

#[test]
fn a_pattern_costs_a_bounded_time_to_compile() {
    let wide = "[\u{1}-\u{10ffff}]";
    for (re, why) in [
        ("a".repeat((64 << 10) + 1), "over 65536 bytes"),
        (
            format!("(?i)[{}]", wide.repeat(5000)),
            "wide character classes",
        ),
        (
            format!("(?i)[{}]", vec![wide; 100].join("&&")),
            "wide character classes",
        ),
        ("\\p{L}|".repeat(65), "wide character classes"),
        (
            format!("[{}]", "\\P{Lu}".repeat(65)),
            "wide character classes",
        ),
    ] {
        let err = Pattern::new(&re).expect_err("too costly").to_string();
        assert!(err.contains(why) && err.len() < 1000, "{err}");
    }
    for re in [
        "[\\p{L}\\p{N}_]+".repeat(20),
        "[^\"]*,".repeat(900),
        "[\\w&&[^k]]".repeat(20),
        format!("[{}]", "aé".repeat(10_000)),
    ] {
        assert_eq!(Pattern::new(&re).err(), None);
    }
}

#[test]
fn a_folded_needle_holds_what_the_folded_pattern_matches() {
    let fold = Flags {
        ignore_case: true,
        ..Flags::default()
    };
    for (re, text, want) in [
        ("[ab--B]", "A", &["A"][..]),
        ("[ab&&aB]", "b", &[]),
        ("[aB~~b]", "A", &["A"]),
        ("[^[^ab][^aB]]", "b", &[]),
        ("fn \\w+_limit", "FN x_Limit", &["_LIMIT"]),
        ("todo|fix2me", "Fix2Me", &["TODO", "FIX2ME"]),
        ("x(?:ok)+y", "XOKOKY", &["XOK"]),
        ("ask", "a\u{17f}\u{212a}", &["ASK"]),
        ("(?-i:a)b", "aB", &["aB"]),
        ("[ab]", "B", &[]),
    ] {
        let p = Pattern::with(re, fold).expect("valid pattern");
        assert!(p.is_match(text), "{re}");
        assert_eq!(p.needles(), want, "{re}");
        let found =
            Finder::new(p.needles(), true).is_none_or(|f| f.find(text.as_bytes(), 0).is_some());
        assert!(found, "{re}");
    }
}

#[test]
fn a_fixed_dot_matches_only_a_dot() {
    let flags = Flags {
        fixed: true,
        ..Flags::default()
    };
    let pattern = Pattern::with("v1.2", flags).expect("valid pattern");
    assert!(pattern.is_match("at v1.2 now"));
    assert!(!pattern.is_match("at v1x2 now"));
}

#[test]
fn a_fixed_star_matches_only_a_star() {
    let flags = Flags {
        fixed: true,
        ..Flags::default()
    };
    let pattern = Pattern::with("a*b", flags).expect("valid pattern");
    assert!(pattern.is_match("at a*b now"));
    assert!(!pattern.is_match("at aab now"));
}
