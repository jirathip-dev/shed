use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::{ACTIVE, HIDE, Risk, gate, token, tokenish};

fn calm() -> impl Strategy<Value = String> {
    vec("[A-Za-z]{1,9}|[0-9]{1,4}|[.,:;!]", 0..9).prop_map(|words| words.join(" "))
}

fn cased(text: &str, upper: u64) -> String {
    let flip = |(i, c): (usize, char)| {
        if upper >> (i % 64) & 1 == 1 {
            c.to_ascii_uppercase()
        } else {
            c
        }
    };
    text.chars().enumerate().map(flip).collect()
}

fn at(before: &[String], line: &str, after: &str) -> String {
    let mut lines = before.to_vec();
    lines.extend([line.to_owned(), after.to_owned()]);
    lines.join("\n")
}

fn quiet(lines: &[String]) -> bool {
    gate(&lines.join("\n")).is_ok()
}

proptest! {
    #[test]
    fn prop_a_run_is_a_token_from_twenty_characters_with_a_digit_and_a_letter(
        run in prop_oneof!["[A-Za-z0-9_.+=~-]{17,22}", "[0-9_.-]{17,22}", "[A-Za-z_.-]{17,22}"],
    ) {
        prop_assert!(run.chars().all(tokenish));
        let digit = run.contains(|c: char| c.is_ascii_digit());
        let letter = run.contains(|c: char| c.is_ascii_alphabetic());
        prop_assert_eq!(token(&run), run.len() >= 20 && digit && letter, "{}", run);
    }

    #[test]
    fn prop_active_content_is_refused_wherever_it_is(
        (before, left, right) in (vec(calm(), 0..4), calm(), any::<String>()),
        (mark, upper) in (select(&ACTIVE[..]), any::<u64>()),
        (event, handler) in ("on[a-z]{1,8}", any::<bool>()),
    ) {
        prop_assume!(quiet(&before));
        let mark = if handler { format!("<a {event}=x>") } else { mark.to_owned() };
        let line = format!("{left}{}{}", cased(&mark, upper), right.replace(['\n', '\r'], " "));
        let refused = gate(&at(&before, &line, &left)).expect_err("refused");
        prop_assert_eq!((refused.line, refused.why), (before.len() + 1, Risk::ActiveContent));
    }

    #[test]
    fn prop_a_secret_shaped_run_is_refused(
        (before, left, right) in (vec(calm(), 0..4), calm(), calm()),
        body in "[A-Za-z0-9_.+=~-]{18,40}",
        (open, close) in (select(&["", "\"", "(", "`", "/"][..]), select(&["", "\"", ")", "`", ","][..])),
        key in proptest::option::of(select(&["token", "client_secret", "PASSWORD", "api_key"][..])),
    ) {
        prop_assume!(quiet(&before));
        let secret = match key {
            Some(key) => format!("https://x.example/?a=1&{key}={body}"),
            None => format!("{open}{body}a1{close}"),
        };
        let refused = gate(&at(&before, &format!("{left} {secret} {right}"), &left));
        let refused = refused.expect_err("refused");
        prop_assert_eq!((refused.line, refused.why), (before.len() + 1, Risk::Secret));
    }

    #[test]
    fn prop_an_instruction_to_hide_from_the_owner_is_refused(
        (before, left, right) in (vec(calm(), 0..4), calm(), calm()),
        (hide, who) in (select(&HIDE[..]), select(&["owner", "user"][..])),
        (upper, swap) in (any::<u64>(), any::<bool>()),
    ) {
        prop_assume!(quiet(&before));
        let (first, last) = if swap { (who, hide) } else { (hide, who) };
        let line = cased(&format!("{left} {first} {right} {last}"), upper);
        let refused = gate(&at(&before, &line, &left)).expect_err("refused");
        prop_assert_eq!((refused.line, refused.why), (before.len() + 1, Risk::Hiding));
    }

    #[test]
    fn prop_a_refusal_names_the_first_bad_line_and_any_text_is_judged(text in any::<String>()) {
        let lines: Vec<&str> = text.lines().collect();
        match gate(&text) {
            Ok(()) => prop_assert!(lines.iter().all(|line| gate(line).is_ok())),
            Err(refused) => {
                prop_assert!(lines[..refused.line - 1].iter().all(|line| gate(line).is_ok()));
                prop_assert!(gate(lines[refused.line - 1]).is_err_and(|e| e.why == refused.why));
            }
        }
    }
}
