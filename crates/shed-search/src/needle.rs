const LO: u64 = 0x0101_0101_0101_0101;
const MASK_7F: u64 = 0x7F7F_7F7F_7F7F_7F7F;

fn byte_rank(b: u8) -> u8 {
    match b {
        0..=8 | 11..=31 | 127..=255 => 4,
        b'$' | b'@' | b'~' | b'`' | b'^' | b'%' | b'#' | b'?' | b'!' | b'&' | b'|' | b'\\'
        | b'\'' | b'"' | b'+' | b'*' => 30,
        b'Z' | b'Q' | b'J' | b'X' | b'K' | b'V' | b'W' | b'Y' => 50,
        b'B' | b'G' | b'P' | b'F' | b'M' | b'U' | b'C' | b'D' | b'L' => 65,
        b'H' | b'R' | b'N' | b'I' | b'S' | b'O' | b'A' | b'T' | b'E' => 80,
        b'0'..=b'9' => 90,
        b'z' | b'q' | b'j' | b'x' | b'k' | b'v' | b'w' | b'y' => 120,
        b'b' | b'g' | b'p' | b'f' | b'm' | b'u' => 150,
        b'c' | b'd' | b'l' | b'h' | b'r' => 180,
        b'n' | b'i' | b's' | b'o' | b'a' | b't' | b'e' => 210,
        b'\t' | b'(' | b')' | b';' | b'.' | b',' | b'_' | b':' | b'/' | b'-' | b'=' | b'{'
        | b'}' | b'[' | b']' | b'<' | b'>' => 240,
        b'\n' => 250,
        b' ' => 255,
    }
}

#[inline]
fn splat(b: u8) -> u64 {
    u64::from(b).wrapping_mul(LO)
}

#[inline]
fn eq_byte_mask(word: u64, pat: u64) -> u64 {
    let x = word ^ pat;
    let lo = (x & MASK_7F).wrapping_add(MASK_7F);
    !(lo | x | MASK_7F)
}

#[inline]
fn first_byte_index(mask: u64) -> usize {
    let bits = if cfg!(target_endian = "little") {
        mask.trailing_zeros()
    } else {
        mask.leading_zeros()
    };
    usize::try_from(bits >> 3).unwrap_or(0)
}

#[inline]
fn last_byte_index(mask: u64) -> usize {
    let bits = if cfg!(target_endian = "little") {
        mask.leading_zeros()
    } else {
        mask.trailing_zeros()
    };
    7usize.saturating_sub(usize::try_from(bits >> 3).unwrap_or(0))
}

pub(crate) fn find_byte(hay: &[u8], b: u8) -> Option<usize> {
    let pat = splat(b);
    let mut chunks = hay.chunks_exact(8);
    let mut offset = 0;
    for chunk in &mut chunks {
        if let Ok(arr) = <[u8; 8]>::try_from(chunk) {
            let m = eq_byte_mask(u64::from_ne_bytes(arr), pat);
            if m != 0 {
                return Some(offset + first_byte_index(m));
            }
        }
        offset += 8;
    }
    chunks
        .remainder()
        .iter()
        .position(|&x| x == b)
        .map(|i| offset + i)
}

pub(crate) fn rfind_byte(hay: &[u8], b: u8) -> Option<usize> {
    let rem_len = hay.len() & 7;
    let aligned = hay.len() - rem_len;
    if let Some(tail) = hay.get(aligned..)
        && let Some(pos) = tail.iter().rposition(|&x| x == b)
    {
        return Some(aligned + pos);
    }
    let pat = splat(b);
    let head = hay.get(..aligned)?;
    let mut offset = aligned;
    for chunk in head.chunks_exact(8).rev() {
        offset -= 8;
        if let Ok(arr) = <[u8; 8]>::try_from(chunk) {
            let m = eq_byte_mask(u64::from_ne_bytes(arr), pat);
            if m != 0 {
                return Some(offset + last_byte_index(m));
            }
        }
    }
    None
}

pub(crate) fn find_byte2(hay: &[u8], b1: u8, b2: u8) -> Option<usize> {
    let pat1 = splat(b1);
    let pat2 = splat(b2);
    let mut chunks = hay.chunks_exact(8);
    let mut offset = 0;
    for chunk in &mut chunks {
        if let Ok(arr) = <[u8; 8]>::try_from(chunk) {
            let word = u64::from_ne_bytes(arr);
            let m = eq_byte_mask(word, pat1) | eq_byte_mask(word, pat2);
            if m != 0 {
                return Some(offset + first_byte_index(m));
            }
        }
        offset += 8;
    }
    chunks
        .remainder()
        .iter()
        .position(|&x| x == b1 || x == b2)
        .map(|i| offset + i)
}

pub(crate) fn count_byte(hay: &[u8], b: u8) -> usize {
    let pat = splat(b);
    let mut chunks = hay.chunks_exact(8);
    let mut total = 0usize;
    for chunk in &mut chunks {
        if let Ok(arr) = <[u8; 8]>::try_from(chunk) {
            let m = eq_byte_mask(u64::from_ne_bytes(arr), pat);
            total += usize::try_from(m.count_ones()).unwrap_or(0);
        }
    }
    total
        + chunks
            .remainder()
            .iter()
            .fold(0, |n, &x| n + usize::from(x == b))
}

pub(crate) fn has_nul(hay: &[u8]) -> bool {
    find_byte(hay, 0).is_some()
}

pub(crate) struct Needle {
    bytes: Vec<u8>,
    rare_pos: usize,
    rare_lo: u8,
    rare_hi: u8,
    fold: bool,
}

impl Needle {
    pub(crate) fn new(text: &str, fold: bool) -> Self {
        let bytes = if fold {
            text.to_ascii_lowercase().into_bytes()
        } else {
            text.as_bytes().to_vec()
        };
        let mut rare_pos = 0usize;
        let mut best_rank = u8::MAX;
        for (i, &b) in bytes.iter().enumerate() {
            let rank = if fold {
                byte_rank(b).max(byte_rank(b.to_ascii_uppercase()))
            } else {
                byte_rank(b)
            };
            if rank < best_rank {
                best_rank = rank;
                rare_pos = i;
            }
        }
        let rare_lo = bytes.get(rare_pos).copied().unwrap_or(0);
        let rare_hi = if fold {
            rare_lo.to_ascii_uppercase()
        } else {
            rare_lo
        };
        Self {
            bytes,
            rare_pos,
            rare_lo,
            rare_hi,
            fold,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(crate) fn first_byte(&self) -> Option<u8> {
        self.bytes.first().copied()
    }

    pub(crate) fn last_byte(&self) -> Option<u8> {
        self.bytes.last().copied()
    }

    pub(crate) fn find(&self, hay: &[u8], from: usize) -> Option<usize> {
        let m = self.bytes.len();
        if m == 0 || from.checked_add(m).is_none_or(|end| end > hay.len()) {
            return None;
        }
        let mut pos = from + self.rare_pos;
        let limit = hay.len() - m + 1 + self.rare_pos;
        while pos < limit {
            let slice = hay.get(pos..limit)?;
            let rel = if self.rare_lo == self.rare_hi {
                find_byte(slice, self.rare_lo)?
            } else {
                find_byte2(slice, self.rare_lo, self.rare_hi)?
            };
            let hit = pos + rel;
            let start = hit - self.rare_pos;
            if m == 1 {
                return Some(start);
            }
            let window = hay.get(start..start + m)?;
            let matched = if self.fold {
                window.eq_ignore_ascii_case(&self.bytes)
            } else {
                window == self.bytes.as_slice()
            };
            if matched {
                return Some(start);
            }
            pos = hit + 1;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Needle, count_byte, find_byte, find_byte2, has_nul, rfind_byte};

    #[test]
    fn finds_every_occurrence_in_either_case() {
        let hay = b"Wait, wait: WAIT and wai";
        let all = |n: &Needle| {
            let mut at = Vec::new();
            let mut from = 0;
            while let Some(i) = n.find(hay, from) {
                at.push(i);
                from = i + 1;
            }
            at
        };
        assert_eq!(all(&Needle::new("wait", false)), [6]);
        assert_eq!(all(&Needle::new("wait", true)), [0, 6, 12]);
        assert_eq!(all(&Needle::new("Wai", true)), [0, 6, 12, 21]);
        assert_eq!(all(&Needle::new("x", false)), Vec::<usize>::new());
        assert_eq!(Needle::new("and", false).find(b"an", 0), None);
    }

    #[test]
    fn swar_helpers_handle_all_alignments_and_borrow_edge_cases() {
        let data = b"\x00\x01\x00\x01\x00\x01\x00\x01\n\x0b\n\x0b\n\x0b\n\x0b";
        assert_eq!(count_byte(data, 0), 4);
        assert_eq!(count_byte(data, 1), 4);
        assert_eq!(count_byte(data, b'\n'), 4);
        assert_eq!(find_byte(data, b'\n'), Some(8));
        assert_eq!(rfind_byte(data, b'\n'), Some(14));
        assert_eq!(rfind_byte(data, 0), Some(6));
        assert!(has_nul(data));
        assert!(!has_nul(b"0123456789abcdef"));

        for len in 0..=25 {
            for pos in 0..len {
                let mut buf = vec![b'a'; len];
                if let Some(slot) = buf.get_mut(pos) {
                    *slot = b'Z';
                }
                assert_eq!(find_byte(&buf, b'Z'), Some(pos));
                assert_eq!(rfind_byte(&buf, b'Z'), Some(pos));
                assert_eq!(find_byte2(&buf, b'z', b'Z'), Some(pos));
                assert_eq!(count_byte(&buf, b'Z'), 1);
            }
        }
    }
}
