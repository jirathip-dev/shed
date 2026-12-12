use crate::parse::Node;

pub(crate) const PROGRAM_MAX: usize = 4000;

fn set_bit(bits: &mut [u64; 2], b: u8) {
    let idx = usize::from(b >> 6);
    if let Some(word) = bits.get_mut(idx) {
        *word |= 1u64 << (b & 63);
    }
}

fn has_bit(bits: &[u64; 2], b: u8) -> bool {
    let idx = usize::from(b >> 6);
    bits.get(idx)
        .is_some_and(|&word| (word & (1u64 << (b & 63))) != 0)
}

fn single_char(mut iter: impl Iterator<Item = char>) -> Option<char> {
    let first = iter.next()?;
    iter.next().is_none().then_some(first)
}

pub(crate) fn same_folded(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(&b);
    }
    a.to_lowercase().eq(b.to_lowercase())
        || match (single_char(a.to_uppercase()), single_char(b.to_uppercase())) {
            (Some(ua), Some(ub)) => ua == ub,
            _ => false,
        }
}

pub(crate) fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub(crate) fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[derive(Debug, Clone)]
pub(crate) struct CharClass {
    ascii: [u64; 2],
    non_ascii: Option<Box<[(char, char)]>>,
    negated: bool,
}

impl CharClass {
    pub(crate) fn compile(ranges: &[(char, char)], negated: bool, fold: bool) -> Self {
        let mut ascii = [0u64; 2];
        let mut non_ascii = Vec::new();
        for &(a, b) in ranges {
            if a <= '\x7f' {
                let lo = u8::try_from(u32::from(a)).unwrap_or(0);
                let hi = u8::try_from(u32::from(b.min('\x7f'))).unwrap_or(127);
                for byte in lo..=hi {
                    set_bit(&mut ascii, byte);
                    if fold {
                        set_bit(&mut ascii, byte.to_ascii_lowercase());
                        set_bit(&mut ascii, byte.to_ascii_uppercase());
                    }
                }
            }
            if b > '\x7f' {
                let lo = if a > '\x7f' { a } else { '\u{80}' };
                non_ascii.push((lo, b));
                if fold {
                    if (lo..=b).contains(&'\u{017f}') {
                        set_bit(&mut ascii, b's');
                        set_bit(&mut ascii, b'S');
                    }
                    if (lo..=b).contains(&'\u{212a}') {
                        set_bit(&mut ascii, b'k');
                        set_bit(&mut ascii, b'K');
                    }
                }
            }
        }
        if negated {
            let [lo, hi] = ascii;
            ascii = [!lo, !hi];
        }
        let non_ascii = (!non_ascii.is_empty()).then(|| non_ascii.into_boxed_slice());
        Self {
            ascii,
            non_ascii,
            negated,
        }
    }

    pub(crate) fn matches_ascii(&self, b: u8) -> bool {
        b < 128 && has_bit(&self.ascii, b)
    }

    pub(crate) fn ascii_mask(&self) -> [u64; 2] {
        self.ascii
    }

    fn has_positive(&self, c: char) -> bool {
        if c.is_ascii() {
            return u8::try_from(u32::from(c))
                .is_ok_and(|b| has_bit(&self.ascii, b) != self.negated);
        }
        self.non_ascii
            .as_deref()
            .is_some_and(|rs| rs.iter().any(|&(a, b)| (a..=b).contains(&c)))
    }

    pub(crate) fn matches(&self, c: char, fold: bool) -> bool {
        if c.is_ascii() {
            return u8::try_from(u32::from(c)).is_ok_and(|b| has_bit(&self.ascii, b));
        }
        let mut hit = self.has_positive(c);
        if !hit && fold {
            if let Some(lo) = single_char(c.to_lowercase()) {
                hit |= self.has_positive(lo);
            }
            if !hit && let Some(up) = single_char(c.to_uppercase()) {
                hit |= self.has_positive(up);
                if !hit && let Some(lo) = single_char(up.to_lowercase()) {
                    hit |= self.has_positive(lo);
                }
            }
        }
        hit != self.negated
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Inst {
    Char(char),
    Any,
    Class(CharClass),
    Start,
    End,
    Word,
    NotWord,
    Split(usize, usize),
    Jmp(usize),
    Match,
}

impl Inst {
    pub(crate) fn ascii_mask(&self, fold: bool) -> Option<[u64; 2]> {
        match self {
            Self::Any => Some([u64::MAX, u64::MAX]),
            Self::Class(cls) => Some(cls.ascii_mask()),
            Self::Char(c) => {
                let mut mask = [0u64; 2];
                if let Ok(b) = u8::try_from(u32::from(*c))
                    && b < 128
                {
                    set_bit(&mut mask, b);
                    if fold {
                        set_bit(&mut mask, b.to_ascii_lowercase());
                        set_bit(&mut mask, b.to_ascii_uppercase());
                    }
                } else if fold {
                    if *c == '\u{017f}' {
                        set_bit(&mut mask, b's');
                        set_bit(&mut mask, b'S');
                    } else if *c == '\u{212a}' {
                        set_bit(&mut mask, b'k');
                        set_bit(&mut mask, b'K');
                    }
                }
                Some(mask)
            }
            _ => None,
        }
    }

    pub(crate) fn matches_ascii(&self, b: u8, fold: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Class(cls) => cls.matches_ascii(b),
            Self::Char(want) => {
                if let Ok(w) = u8::try_from(u32::from(*want))
                    && w < 128
                {
                    b == w || (fold && b.eq_ignore_ascii_case(&w))
                } else {
                    fold && same_folded(char::from(b), *want)
                }
            }
            _ => false,
        }
    }

    pub(crate) fn matches_char(&self, c: char, fold: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Char(want) => c == *want || (fold && same_folded(c, *want)),
            Self::Class(cls) => cls.matches(c, fold),
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ByteClasses {
    pub(crate) map: [u8; 128],
    pub(crate) reps: [u8; 128],
    pub(crate) word: [bool; 128],
    pub(crate) count: usize,
}

impl ByteClasses {
    pub(crate) fn build(prog: &[Inst], fold: bool) -> Self {
        let mut map = [0u8; 128];
        let mut count = 1usize;
        let has_word = prog
            .iter()
            .any(|inst| matches!(inst, Inst::Word | Inst::NotWord));
        if has_word {
            let mut word_mask = [0u64; 2];
            for b in 0..128u8 {
                if is_word_byte(b) {
                    set_bit(&mut word_mask, b);
                }
            }
            refine(&mut map, &mut count, word_mask);
        }
        for inst in prog {
            if let Some(mask) = inst.ascii_mask(fold) {
                refine(&mut map, &mut count, mask);
                if count == 128 {
                    break;
                }
            }
        }
        let mut reps = [0u8; 128];
        let mut word = [false; 128];
        let mut seen = [false; 128];
        for b in 0..128u8 {
            let Some(&cls) = map.get(usize::from(b)) else {
                continue;
            };
            let idx = usize::from(cls);
            if let Some(slot) = seen.get_mut(idx)
                && !*slot
            {
                *slot = true;
                if let Some(rep) = reps.get_mut(idx) {
                    *rep = b;
                }
                if let Some(w) = word.get_mut(idx) {
                    *w = is_word_byte(b);
                }
            }
        }
        Self {
            map,
            reps,
            word,
            count,
        }
    }
}

fn refine(map: &mut [u8; 128], count: &mut usize, mask: [u64; 2]) {
    if *count >= 128 || mask == [0, 0] || mask == [u64::MAX, u64::MAX] {
        return;
    }
    let mut seen_in = [false; 128];
    let mut seen_out = [false; 128];
    for b in 0..128u8 {
        let Some(&cls) = map.get(usize::from(b)) else {
            continue;
        };
        let target = if has_bit(&mask, b) {
            seen_in.get_mut(usize::from(cls))
        } else {
            seen_out.get_mut(usize::from(cls))
        };
        if let Some(slot) = target {
            *slot = true;
        }
    }
    let mut split = [u8::MAX; 128];
    let prev_count = *count;
    for cls in 0..prev_count {
        if seen_in.get(cls) == Some(&true)
            && seen_out.get(cls) == Some(&true)
            && let Ok(next_id) = u8::try_from(*count)
            && let Some(slot) = split.get_mut(cls)
        {
            *slot = next_id;
            *count += 1;
        }
    }
    if *count == prev_count {
        return;
    }
    for b in 0..128u8 {
        if !has_bit(&mask, b) {
            continue;
        }
        if let Some(slot) = map.get_mut(usize::from(b)) {
            let next = split.get(usize::from(*slot)).copied().unwrap_or(u8::MAX);
            if next != u8::MAX {
                *slot = next;
            }
        }
    }
}

fn patch(prog: &mut [Inst], at: usize, inst: Inst) {
    if let Some(slot) = prog.get_mut(at) {
        *slot = inst;
    }
}

pub(crate) fn emit(node: &Node, fold: bool, prog: &mut Vec<Inst>) {
    if prog.len() > PROGRAM_MAX {
        return;
    }
    match node {
        Node::Char(c) => prog.push(Inst::Char(*c)),
        Node::Any => prog.push(Inst::Any),
        Node::Class(ranges, negated) => {
            prog.push(Inst::Class(CharClass::compile(ranges, *negated, fold)));
        }
        Node::Start => prog.push(Inst::Start),
        Node::End => prog.push(Inst::End),
        Node::Word => prog.push(Inst::Word),
        Node::NotWord => prog.push(Inst::NotWord),
        Node::Cat(seq) => seq.iter().for_each(|n| emit(n, fold, prog)),
        Node::Alt(arms) => {
            let Some((last, rest)) = arms.split_last() else {
                return;
            };
            let mut jumps = Vec::new();
            for arm in rest {
                let split = prog.len();
                prog.push(Inst::Split(split + 1, 0));
                emit(arm, fold, prog);
                jumps.push(prog.len());
                prog.push(Inst::Jmp(0));
                let end = prog.len();
                patch(prog, split, Inst::Split(split + 1, end));
            }
            emit(last, fold, prog);
            let end = prog.len();
            for jump in jumps {
                patch(prog, jump, Inst::Jmp(end));
            }
        }
        Node::Rep(inner, min, max) => {
            for _ in 0..*min {
                emit(inner, fold, prog);
            }
            if let Some(max) = max {
                let mut splits = Vec::new();
                for _ in *min..*max {
                    splits.push(prog.len());
                    prog.push(Inst::Split(0, 0));
                    emit(inner, fold, prog);
                }
                let end = prog.len();
                for split in splits {
                    patch(prog, split, Inst::Split(split + 1, end));
                }
            } else {
                let split = prog.len();
                prog.push(Inst::Split(split + 1, 0));
                emit(inner, fold, prog);
                prog.push(Inst::Jmp(split));
                let end = prog.len();
                patch(prog, split, Inst::Split(split + 1, end));
            }
        }
    }
}
