use serde::Deserialize;
use shed_proto::ToolOutput;

const LIMIT: usize = 8 * 1024;
const HELD: usize = 2 * LIMIT;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub(crate) struct Tail {
    text: String,
    cut: u64,
}

impl From<String> for Tail {
    fn from(text: String) -> Self {
        Self::from(text.as_str())
    }
}

impl From<&str> for Tail {
    fn from(text: &str) -> Self {
        let mut tail = Self::default();
        tail.push(text);
        tail
    }
}

impl Tail {
    pub(crate) fn push(&mut self, piece: &str) {
        let (skipped, kept) = piece.split_at(over(piece, HELD));
        if !skipped.is_empty() {
            self.count(self.text.len() + skipped.len());
            self.text.clear();
        }
        self.text.push_str(kept);
        if self.text.len() > 2 * HELD {
            self.trim(HELD);
        }
    }

    pub(crate) fn uncut(&self) -> Option<&str> {
        (self.cut == 0).then_some(&self.text)
    }

    pub(crate) fn shown(mut self) -> Option<ToolOutput> {
        self.text
            .truncate(self.text.trim_end_matches(['\n', '\r']).len());
        self.trim(LIMIT);
        let Self { text, cut } = self;
        let cut = (cut > 0).then_some(cut);
        (cut.is_some() || !text.trim().is_empty()).then_some(ToolOutput { text, cut })
    }

    fn trim(&mut self, to: usize) {
        let at = over(&self.text, to);
        self.text.drain(..at);
        self.count(at);
    }

    fn count(&mut self, bytes: usize) {
        self.cut += u64::try_from(bytes).unwrap_or(u64::MAX);
    }
}

fn over(text: &str, limit: usize) -> usize {
    text.ceil_char_boundary(text.len().saturating_sub(limit))
}

#[cfg(test)]
mod props;

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(tail: Tail) -> (String, Option<u64>) {
        let shown = tail.shown().expect("an output");
        (shown.text, shown.cut)
    }

    #[test]
    fn an_output_up_to_the_limit_is_whole_and_a_longer_one_keeps_its_end_and_counts_the_rest() {
        let text = "x".repeat(LIMIT);
        assert_eq!(shown(Tail::from(&*text)), (text.clone(), None));
        assert_eq!(shown(Tail::from(format!("{text}\n"))), (text.clone(), None));
        let long = format!("start{}end", "x".repeat(LIMIT));
        let (kept, cut) = shown(Tail::from(&*long));
        assert_eq!((kept.len(), cut), (LIMIT, Some(8)));
        assert!(kept.ends_with("xend"));
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        for lead in 0..4 {
            let long = format!("{}{}", "a".repeat(lead), "ก🙂".repeat(LIMIT / 4));
            for tail in [Tail::from(&*long), {
                let mut tail = Tail::default();
                long.chars().for_each(|c| tail.push(&c.to_string()));
                tail
            }] {
                let (kept, cut) = shown(tail);
                assert!(kept.len() <= LIMIT && kept.len() > LIMIT - 4);
                assert!(long.ends_with(&kept));
                assert_eq!(cut, u64::try_from(long.len() - kept.len()).ok());
            }
        }
    }

    #[test]
    fn pieces_add_up_in_bounded_memory_however_many_there_are() {
        let mut tail = Tail::default();
        let piece = format!("{}\n", "y".repeat(999));
        for _ in 0..20_000 {
            tail.push(&piece);
            assert!(tail.text.capacity() <= 4 * HELD);
        }
        tail.push(&"z".repeat(5_000_000));
        assert!(tail.text.capacity() <= 4 * HELD);
        tail.push("last\n");
        let (kept, cut) = shown(tail);
        assert!(kept.ends_with("zlast"));
        assert_eq!((kept.len(), cut), (LIMIT, Some(25_000_004 - 8_192)));
    }

    #[test]
    fn nothing_printed_is_no_output() {
        for text in ["", "\n", " \r\n"] {
            assert_eq!(Tail::from(text).shown(), None, "{text:?}");
        }
    }
}
