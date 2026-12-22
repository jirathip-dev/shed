use crate::file::looks_like_a_key;

const MASK: &str = "***";

/// `arg` with what looks like a key (the whole argument or a `name=` value) replaced by `***`.
#[must_use]
pub fn arg(arg: &str) -> String {
    if looks_like_a_key(arg) {
        return MASK.to_owned();
    }
    match arg.split_once('=') {
        Some((name, value)) if looks_like_a_key(value) => format!("{name}={MASK}"),
        _ => arg.to_owned(),
    }
}

fn query(query: &str) -> String {
    let pair = |pair: &str| match pair.split_once('=') {
        Some((name, value)) if looks_like_a_key(value) => format!("{name}={MASK}"),
        _ if looks_like_a_key(pair) => MASK.to_owned(),
        _ => pair.to_owned(),
    };
    query.split('&').map(pair).collect::<Vec<_>>().join("&")
}

/// `url` with its `user:pass@` and key-like query values replaced by `***`.
#[must_use]
pub fn url(url: &str) -> String {
    let Some((scheme, after)) = url.split_once("://") else {
        return url.to_owned();
    };
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let Some((authority, rest)) = after.split_at_checked(end) else {
        return url.to_owned();
    };
    let host = authority.rsplit_once('@').map_or_else(
        || authority.to_owned(),
        |(_, host)| format!("{MASK}@{host}"),
    );
    let (before_fragment, fragment) = match rest.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (rest, None),
    };
    let rest = match before_fragment.split_once('?') {
        Some((path, q)) => format!("{path}?{}", query(q)),
        None => before_fragment.to_owned(),
    };
    let fragment = fragment.map(|f| format!("#{f}")).unwrap_or_default();
    format!("{scheme}://{host}{rest}{fragment}")
}
