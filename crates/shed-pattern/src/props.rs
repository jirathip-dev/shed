use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::{Finder, Flags, Pattern};

fn atom() -> impl Strategy<Value = String> {
    const ATOMS: &[&str] = &[
        "a", "b", "k", "s", "_", "-", " ", "é", "ſ", "K", ".", "\\d", "\\D", "\\w", "\\W", "\\s",
        "\\S", "[ab]", "[^a]", "[a-k0-9]", "[^\\w]", "[é-ſ]", "\\x41", "\\u00e9", "^", "$", "\\b",
        "\\B", "",
    ];
    select(ATOMS).prop_map(str::to_owned)
}

fn set() -> impl Strategy<Value = String> {
    let letters = || vec(select(&["a", "b", "A", "B"][..]), 1..4).prop_map(|all| all.concat());
    let op = select(&["&&", "--", "~~", "^"][..]);
    (letters(), op, letters()).prop_map(|(a, op, b)| match op {
        "^" => format!("[^[^{a}][^{b}]]"),
        _ => format!("[{a}{op}{b}]"),
    })
}

fn regex(atom: impl Strategy<Value = String> + 'static) -> impl Strategy<Value = String> {
    atom.prop_recursive(4, 24, 4, |inner| {
        let count = select(&["*", "+", "?", "*?", "{2}", "{0,3}", "{1,}"][..]);
        prop_oneof![
            vec(inner.clone(), 1..4).prop_map(|parts| parts.concat()),
            vec(inner.clone(), 2..4).prop_map(|arms| format!("(?:{})", arms.join("|"))),
            (inner, count).prop_map(|(body, count)| format!("({body}){count}")),
        ]
    })
}

fn plain() -> impl Strategy<Value = String> {
    vec(
        select(
            &[
                "a", "k", "s", "_", "é", ".", "\\d", "\\w", "[ab]", "^", "$", "b*",
            ][..],
        ),
        0..6,
    )
    .prop_map(|parts| parts.concat())
}

fn flags() -> impl Strategy<Value = Flags> {
    any::<(bool, bool)>().prop_map(|(ignore_case, word)| Flags {
        ignore_case,
        word,
        fixed: false,
    })
}

fn text() -> impl Strategy<Value = String> {
    let chars = select(
        &[
            'a', 'b', 'A', 'k', 'K', 's', '0', '_', '-', ' ', 'é', 'ſ', 'ı', '\u{212a}',
        ][..],
    );
    let ascii = select(&['a', 'b', 'A', 'k', 's', '0', '_', '-', ' '][..]);
    prop_oneof![
        vec(chars, 0..12).prop_map(String::from_iter),
        vec(ascii, 0..200).prop_map(String::from_iter),
    ]
}

proptest! {
    #[test]
    fn prop_a_match_holds_a_needle((re, flags) in (regex(prop_oneof![3 => atom(), 1 => set()]), flags()), text in text()) {
        if let Ok(p) = Pattern::with(&re, flags) {
            let finder = Finder::new(p.needles(), flags.ignore_case);
            let held = finder.is_none_or(|f| f.find(text.as_bytes(), 0).is_some());
            prop_assert!(held || !p.is_match(&text), "{:?} {:?}", re, p.needles());
        }
    }

    #[test]
    fn prop_a_folded_set_holds_a_needle(set in set()) {
        let p = Pattern::with(&set, Flags { ignore_case: true, ..Flags::default() });
        let p = p.expect("a set compiles");
        let finder = Finder::new(p.needles(), true);
        for text in ["a", "A", "b", "B"] {
            let held = finder.as_ref().is_none_or(|f| f.find(text.as_bytes(), 0).is_some());
            prop_assert!(held || !p.is_match(text), "{:?} {:?} {:?}", set, p.needles(), text);
        }
    }

    #[test]
    fn prop_an_alternation_matches_as_one_of_its_arms(
        (a, b) in (regex(atom()), regex(atom())),
        flags in flags(),
        text in text(),
    ) {
        let hit = |re: &str| Pattern::with(re, flags).map(|p| p.is_match(&text));
        if let (Ok(a_hit), Ok(b_hit), Ok(either)) = (hit(&a), hit(&b), hit(&format!("(?:{a})|(?:{b})"))) {
            prop_assert_eq!(either, a_hit || b_hit, "{:?} {:?}", a, b);
        }
    }

    #[test]
    fn prop_folding_only_adds_matches(re in plain(), text in text()) {
        let [exact, fold] = [false, true].map(|ignore_case| {
            let flags = Flags { ignore_case, ..Flags::default() };
            Pattern::with(&re, flags).expect("a pattern").is_match(&text)
        });
        prop_assert!(fold || !exact, "{:?}", re);
    }

    #[test]
    fn prop_plain_text_matches_as_a_substring(fixed in text(), text in text()) {
        let p = Pattern::with(&fixed, Flags { fixed: true, ..Flags::default() });
        let p = p.expect("plain text compiles");
        prop_assert_eq!(p.is_match(&text), text.contains(&fixed));
        let found = Finder::new(std::slice::from_ref(&fixed), false).expect("plain text").find(text.as_bytes(), 0);
        prop_assert_eq!(found, text.find(&fixed).map(|at| at..at + fixed.len()));
    }

    #[test]
    fn prop_any_text_compiles_or_is_refused(re in any::<String>(), text in any::<String>()) {
        match Pattern::new(&re) {
            Ok(p) => prop_assert!(p.is_match(&text) || !p.is_match(&text)),
            Err(e) => prop_assert!(e.to_string().starts_with("bad pattern")),
        }
    }
}

#[test]
fn a_folded_literal_matches_as_its_class_does() {
    let flags = Flags {
        ignore_case: true,
        ..Flags::default()
    };
    for (re, text) in [("k", "\u{212a}"), ("s", "ſ"), ("é", "É")] {
        let class = format!("[{re}]");
        for re in [re, &class] {
            let p = Pattern::with(re, flags).expect("a pattern");
            assert!(p.is_match(text), "{re} on {text}");
        }
    }
}
