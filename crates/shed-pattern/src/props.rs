use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::{Flags, Pattern, Scratch, Threads};
use crate::dfa::DFA_MAX_STATES;

fn atom() -> impl Strategy<Value = String> {
    const ATOMS: &[&str] = &[
        "a", "b", "k", "s", "_", "-", " ", "é", "ſ", "K", ".", "\\d", "\\D", "\\w", "\\W", "\\s",
        "\\S", "[ab]", "[^a]", "[a-k0-9]", "[^\\w]", "[é-ſ]", "\\x41", "\\u00e9", "^", "$", "\\b",
        "\\B", "",
    ];
    select(ATOMS).prop_map(str::to_owned)
}

fn regex() -> impl Strategy<Value = String> {
    atom().prop_recursive(4, 24, 4, |inner| {
        let count = select(&["*", "+", "?", "*?", "{2}", "{0,3}", "{1,}"][..]);
        prop_oneof![
            vec(inner.clone(), 1..4).prop_map(|parts| parts.concat()),
            vec(inner.clone(), 2..4).prop_map(|arms| format!("(?:{})", arms.join("|"))),
            (inner, count).prop_map(|(body, count)| format!("({body}){count}")),
        ]
    })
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

fn nfa(p: &Pattern, text: &str) -> bool {
    p.vm_is_match(text, &mut Threads::default(), &mut Threads::default())
}

fn unfolded(p: &Pattern, text: &str) -> bool {
    p.flags.ignore_case && p.is_literal() && text.contains(['ſ', 'ı', '\u{212a}'])
}

fn bounded(scratch: &Scratch) -> Result<(), TestCaseError> {
    let [states, interned, ends, rows] = scratch.dfa.sizes();
    prop_assert!(states <= DFA_MAX_STATES);
    prop_assert_eq!([interned, ends, rows], [states; 3]);
    Ok(())
}

proptest! {
    #[test]
    fn prop_the_dfa_the_nfa_and_find_agree(
        patterns in vec((regex(), flags()), 1..4),
        texts in vec(text(), 1..6),
    ) {
        let mut scratch = Scratch::new();
        let patterns: Vec<_> = patterns
            .iter()
            .filter_map(|(re, flags)| Pattern::with(re, *flags).ok())
            .collect();
        for text in &texts {
            for p in &patterns {
                // TODO(#867): the literal fast path folds ASCII only
                if unfolded(p, text) {
                    continue;
                }
                let want = nfa(p, text);
                prop_assert_eq!(p.is_match_with(text, &mut scratch), want, "dfa: {:?}", p);
                prop_assert_eq!(p.is_match(text), want, "is_match: {:?}", p);
                let found = p.find(text);
                prop_assert_eq!(found.is_some(), want, "find: {:?}", p);
                prop_assert_eq!(p.find_with(text, &mut scratch), found);
                if let Some((start, end)) = found {
                    prop_assert!(start <= end && text.get(start..end).is_some());
                }
                bounded(&scratch)?;
            }
        }
    }

    #[test]
    fn prop_a_dfa_past_its_state_cap_still_agrees(
        tail in 10_usize..12,
        text in vec(select(&['a', 'b'][..]), 1_060..1_200).prop_map(String::from_iter),
        end in select(&["", "c", "$"][..]),
    ) {
        let p = Pattern::new(&format!("a[ab]{{{tail}}}{end}")).expect("a pattern");
        let mut scratch = Scratch::new();
        let want = nfa(&p, &text);
        prop_assert_eq!(p.is_match_with(&text, &mut scratch), want);
        bounded(&scratch)?;
    }

    #[test]
    fn prop_a_match_holds_a_needle(re in regex(), text in text()) {
        if let Ok(p) = Pattern::new(&re) {
            let held = p.needles().is_empty() || p.needles().iter().any(|n| text.contains(n));
            prop_assert!(held || !nfa(&p, &text), "{:?} {:?}", re, p.needles());
        }
    }

    #[test]
    fn prop_plain_text_matches_as_a_substring(fixed in text(), text in text()) {
        let p = Pattern::with(&fixed, Flags { fixed: true, ..Flags::default() });
        let p = p.expect("plain text compiles");
        prop_assert_eq!(nfa(&p, &text), text.contains(&fixed));
        prop_assert_eq!(p.find(&text), text.find(&fixed).map(|at| (at, at + fixed.len())));
    }

    #[test]
    fn prop_any_text_compiles_or_is_refused(re in any::<String>(), text in any::<String>()) {
        if let Ok(p) = Pattern::new(&re) {
            prop_assert_eq!(p.is_match_with(&text, &mut Scratch::new()), nfa(&p, &text));
        }
    }
}

#[test]
fn prop_gap_a_folded_literal_still_misses_the_kelvin_sign() {
    let flags = Flags {
        ignore_case: true,
        ..Flags::default()
    };
    let [literal, class] = ["k", "[k]"].map(|re| Pattern::with(re, flags).expect("a pattern"));
    assert!(nfa(&literal, "\u{212a}") && class.is_match("\u{212a}"));
    // TODO(#867): expect a match
    assert!(!literal.is_match("\u{212a}"));
}
