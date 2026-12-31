use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

use super::{HELD, LIMIT, Tail};

fn pieces() -> impl Strategy<Value = Vec<String>> {
    let size = prop_oneof![
        6 => 0..5_usize,
        2 => LIMIT - 3..LIMIT + 3,
        2 => HELD - 3..HELD + 3,
        1 => 2 * HELD..2 * HELD + 3,
    ];
    let piece = (
        select(&["a", "é", "世", "🦀", "\n"][..]),
        size,
        select(&["", "b", "é\n"][..]),
    );
    vec(
        piece.prop_map(|(letter, bytes, end)| letter.repeat(bytes.div_ceil(letter.len())) + end),
        0..9,
    )
}

proptest! {
    #[test]
    fn prop_a_tool_s_output_is_its_own_end_and_every_dropped_byte_is_counted(pieces in pieces()) {
        let mut tail = Tail::default();
        let mut said = String::new();
        for piece in &pieces {
            tail.push(piece);
            said.push_str(piece);
            prop_assert!(said.ends_with(&tail.text));
            prop_assert_eq!(usize::try_from(tail.cut).expect("small") + tail.text.len(), said.len());
            prop_assert!(tail.text.len() <= 2 * HELD);
            prop_assert!(tail.text.len() + 3 >= HELD.min(said.len()));
            prop_assert_eq!(tail.uncut(), (tail.cut == 0).then_some(said.as_str()));
        }
        let whole = said.trim_end_matches(['\n', '\r']);
        let held = tail.text.trim_end_matches(['\n', '\r']).len();
        match tail.shown() {
            None => prop_assert!(said.trim().is_empty()),
            Some(shown) => {
                let cut = usize::try_from(shown.cut.unwrap_or(0)).expect("small");
                prop_assert!(whole.ends_with(&shown.text) && shown.text.len() <= LIMIT);
                if !shown.text.is_empty() {
                    prop_assert_eq!(cut + shown.text.len(), whole.len());
                    prop_assert!(shown.text.len() + 3 >= LIMIT.min(held));
                }
            }
        }
    }
}
