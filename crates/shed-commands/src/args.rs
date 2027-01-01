use serde_json::Value;
use shed_host::lane::Policy;
use shed_host::proto::{Children, Span};

#[derive(clap::Args)]
pub struct Terminal {
    pub name: String,
}

pub fn policy(s: &str) -> Result<Policy, String> {
    serde_json::from_value(Value::String(s.to_owned()))
        .map_err(|_| format!("{s:?}: allow, deny, ask or judge"))
}

pub fn children(s: &str) -> Result<Children, String> {
    serde_json::from_value(Value::String(s.to_owned())).map_err(|_| format!("{s:?}: all or any"))
}

pub fn size(s: &str) -> Result<(u16, u16), String> {
    shed_host::config::size(s).ok_or_else(|| format!("{s:?} is not RxC, e.g. 50x200"))
}

pub fn mem(s: &str) -> Result<u64, String> {
    shed_host::config::mem_mb(s).ok_or_else(|| format!("{s:?} is not a size, e.g. 200M or 4G"))
}

pub fn sandbox(s: &str) -> Result<shed_host::proto::Sandbox, String> {
    serde_json::from_str(s).map_err(|e| format!("not a sandbox: {e}"))
}

pub fn label(s: &str) -> Result<(String, String), String> {
    s.split_once('=')
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .ok_or_else(|| format!("{s:?} is not k=v"))
}

pub fn span(s: &str) -> Result<Span, String> {
    let (start, end) = s.split_once('-').unwrap_or((s, s));
    let line = |n: &str| n.parse::<usize>().ok().filter(|&n| n > 0);
    match (line(start), line(end)) {
        (Some(start), Some(end)) if start <= end => Ok(Span { start, end }),
        _ => Err(format!("{s:?} is not N or N-M, 1-based, N <= M")),
    }
}

pub fn secs(s: &str) -> Result<u64, String> {
    let (n, unit) = s
        .find(|c: char| !c.is_ascii_digit())
        .map_or((s, ""), |i| s.split_at(i));
    let scale = match unit {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => 0,
    };
    let n = n.parse::<u64>().ok().filter(|_| scale > 0);
    n.and_then(|n| n.checked_mul(scale))
        .ok_or_else(|| format!("{s:?} is not a wait, e.g. 90s, 30m or 2h"))
}
