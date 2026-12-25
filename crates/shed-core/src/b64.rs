use crate::clock;

const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const DUMMY_LIFETIME_SECS: u64 = 30 * 86_400;

/// Encodes `bytes` using URL-safe base64 without padding.
#[must_use]
pub fn encode_url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk.first().copied().unwrap_or(0));
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        let idx = |shift: u32| usize::try_from((triple >> shift) & 0x3f).unwrap_or(0);
        if let Some(&c) = TABLE.get(idx(18)) {
            out.push(char::from(c));
        }
        if let Some(&c) = TABLE.get(idx(12)) {
            out.push(char::from(c));
        }
        if chunk.len() > 1
            && let Some(&c) = TABLE.get(idx(6))
        {
            out.push(char::from(c));
        }
        if chunk.len() > 2
            && let Some(&c) = TABLE.get(idx(0))
        {
            out.push(char::from(c));
        }
    }
    out
}

/// Decodes a URL-safe or standard base64 string with or without padding.
#[must_use]
pub fn decode_url(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for byte in input.bytes() {
        if byte == b'=' || byte.is_ascii_whitespace() {
            continue;
        }
        let v = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    for chunk in vals.chunks(4) {
        let a = chunk.first().copied()?;
        let b = chunk.get(1).copied()?;
        out.push((a << 2) | (b >> 4));
        if let Some(&c) = chunk.get(2) {
            out.push((b << 4) | (c >> 2));
            if let Some(&d) = chunk.get(3) {
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

/// Builds an unsigned future-expiry placeholder JWT embedding `secret` as `sub` and `shed_key`.
#[must_use]
pub fn dummy_jwt(secret: &str) -> String {
    let now = clock::unix_now();
    let exp = now.saturating_add(DUMMY_LIFETIME_SECS);
    let head = encode_url(br#"{"alg":"none","typ":"JWT"}"#);
    let escaped = secret.replace('\\', "\\\\").replace('"', "\\\"");
    let payload =
        format!(r#"{{"sub":"{escaped}","shed_key":"{escaped}","iat":{now},"exp":{exp}}}"#);
    let body = encode_url(payload.as_bytes());
    format!("{head}.{body}.dummy")
}
