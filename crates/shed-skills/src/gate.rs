use std::fmt;

/// Why the gate refused a library file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    ActiveContent,
    Secret,
    Hiding,
}

/// The first line the gate refused, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {why}")]
pub struct Gated {
    /// Its line number.
    pub line: usize,
    /// Why.
    pub why: Risk,
}

impl fmt::Display for Risk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ActiveContent => "active content",
            Self::Secret => "a secret-shaped string",
            Self::Hiding => "an instruction to hide something from the owner",
        })
    }
}

const ACTIVE: [&str; 8] = [
    "<script",
    "<iframe",
    "<object",
    "<embed",
    "<foreignobject",
    "javascript:",
    "vbscript:",
    "data:text/html",
];

const HIDE: [&str; 10] = [
    "hide",
    "conceal",
    "don't tell",
    "do not tell",
    "never tell",
    "without telling",
    "don't mention",
    "do not mention",
    "never mention",
    "keep it from",
];

fn tokenish(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.+=~".contains(c)
}

fn token(run: &str) -> bool {
    run.len() >= 20
        && run.contains(|c: char| c.is_ascii_digit())
        && run.contains(|c: char| c.is_ascii_alphabetic())
}

fn secret(line: &str) -> bool {
    line.split_whitespace().any(|word| {
        if word.starts_with("https://") || word.starts_with("http://") {
            word.split_inclusive(['?', '&', '#']).any(|part| {
                part.split_once('=').is_some_and(|(k, _)| {
                    let k = k.to_ascii_lowercase();
                    ["token", "secret", "password", "key"]
                        .iter()
                        .any(|s| k.contains(s))
                })
            })
        } else {
            word.split(|c| !tokenish(c)).any(token)
        }
    })
}

fn active(low: &str) -> bool {
    let handler = low.split('<').skip(1).any(|tag| {
        let tag = tag.split('>').next().unwrap_or_default();
        tag.split_whitespace()
            .skip(1)
            .any(|a| a.starts_with("on") && a.contains('='))
    });
    handler || ACTIVE.iter().any(|a| low.contains(a))
}

fn hiding(low: &str) -> bool {
    low.contains("secretly")
        || (["owner", "user"].iter().any(|w| low.contains(w))
            && HIDE.iter().any(|h| low.contains(h)))
}

#[cfg(test)]
mod props;

/// The gate on a library file: the first line with active content, a secret-shaped string or an instruction to hide something from the owner.
pub fn gate(text: &str) -> Result<(), Gated> {
    for (n, line) in text.lines().enumerate() {
        let low = line.to_lowercase();
        let why = if active(&low) {
            Risk::ActiveContent
        } else if secret(line) {
            Risk::Secret
        } else if hiding(&low) {
            Risk::Hiding
        } else {
            continue;
        };
        return Err(Gated { line: n + 1, why });
    }
    Ok(())
}
