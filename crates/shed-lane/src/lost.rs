use std::net::{IpAddr, Ipv4Addr};

const CUT: [&str; 31] = [
    "connection refused",
    "connectionrefused",
    "econnrefused",
    "connection reset",
    "connectionreset",
    "econnreset",
    "connection closed",
    "connection was closed",
    "closed connection",
    "connection aborted",
    "econnaborted",
    "connection error",
    "connection failed",
    "connection lost",
    "broken pipe",
    "epipe",
    "socket hang up",
    "other side closed",
    "premature close",
    "fetch failed",
    "unable to connect",
    "failed to connect",
    "could not connect",
    "couldn't connect",
    "error sending request",
    "stream disconnected",
    "stream closed before",
    "request timed out",
    "connection timed out",
    "operation timed out",
    "etimedout",
];

const TOWARDS: [&str; 8] = [
    "to",
    "by",
    "from",
    "with",
    "host",
    "econnrefused",
    "econnreset",
    "etimedout",
];

fn ip(name: &str) -> Option<IpAddr> {
    let ip = name.trim_matches(['[', ']']).parse::<IpAddr>().ok()?;
    Some(ip.to_canonical())
}

fn is_tunnel(name: &str) -> bool {
    name == "localhost" || ip(name).is_some_and(|ip| ip == Ipv4Addr::LOCALHOST)
}

fn is_host(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let named = name.chars().all(plain) && name.chars().any(|c| c.is_ascii_alphabetic());
    named || ip(name).is_some()
}

fn is_domain(name: &str) -> bool {
    let last = name.rsplit_once('.').map_or("", |(_, last)| last);
    is_host(name) && last.len() > 1 && last.chars().all(|c| c.is_ascii_alphabetic())
}

fn split_port(word: &str) -> Option<(&str, u16)> {
    let (name, at) = word.rsplit_once(':')?;
    let at = at.trim_end_matches(']').parse().ok()?;
    let name = name.trim_matches(['[', ']']);
    let name = if ip(name).is_some() {
        name
    } else {
        name.rsplit(':').next()?
    };
    Some((name, at))
}

fn links_elsewhere(link: &str, port: u16) -> bool {
    let host = link.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    split_port(host).is_none_or(|(name, at)| at != port || !is_tunnel(name))
}

fn leads_elsewhere(before: [&str; 2], word: &str, next: Option<&str>, port: u16) -> bool {
    if word == "port" {
        let at = next.and_then(|n| n.trim_matches(':').parse::<u16>().ok());
        let [to, name] = before;
        let named = to == "to" && is_host(name) || is_domain(name);
        return at.is_some_and(|at| at != port || named && !is_tunnel(name));
    }
    if let Some((name, at)) = split_port(word)
        && is_host(name)
    {
        return at != port || name != "port" && !is_tunnel(name);
    }
    let far = ip(word).is_some() && !is_tunnel(word);
    far || TOWARDS.contains(&before[1]) && is_domain(word)
}

fn of_another(text: &str, port: u16) -> bool {
    let apart = |c: char| c.is_whitespace() || "()<>{}\"'`,;=|".contains(c);
    let edge = |c: char| !c.is_alphanumeric() && !"[]:/-".contains(c);
    let (mut links, mut words) = (Vec::new(), Vec::new());
    for word in text.split(apart).map(|word| word.trim_matches(edge)) {
        if let Some((scheme, link)) = word.split_once("://") {
            links.extend((scheme != "file").then(|| link.trim_end_matches(':')));
        } else if word
            .rsplit_once('.')
            .is_some_and(|(_, kind)| kind == "sock")
        {
            return true;
        } else {
            let word = word.split('/').next().unwrap_or_default();
            let word = word.strip_suffix(':').unwrap_or(word);
            words.extend((!word.is_empty()).then_some(word));
        }
    }
    let mut before = [""; 2];
    let mut next = words.iter().skip(1);
    links.iter().any(|link| links_elsewhere(link, port))
        || words.iter().any(|word| {
            let leads = leads_elsewhere(before, word, next.next().copied(), port);
            before = [before[1], word];
            leads
        })
}

pub(crate) fn in_error(text: &str, port: u16) -> bool {
    let text = text.to_lowercase();
    CUT.iter().any(|cut| text.contains(cut)) && !of_another(&text, port)
}

fn starts_error(label: &str) -> bool {
    let label = label.trim_end();
    let words = |label: &str| label.split_whitespace().count();
    let glued = |rest: &str| rest.starts_with(char::is_uppercase);
    let mut after = label.char_indices().filter_map(|(at, c)| {
        let rest = label.get(at + c.len_utf8()..)?;
        let ends = ".!?…".contains(c) && glued(rest.trim_start());
        (ends || ":)".contains(c) && glued(rest)).then(|| rest.trim_start())
    });
    let own = after.next_back();
    let whole = !label.contains([':', '(']) && label.to_lowercase().ends_with("error");
    whole && words(label) <= 3 || own.is_some_and(|own| own.ends_with("Error") && words(own) <= 2)
}

pub(crate) fn in_reply(reply: &str, message: usize, port: u16) -> bool {
    let told = |text: &str| {
        let line = text.lines().map(str::trim).rfind(|l| !l.is_empty());
        let line = line.unwrap_or_default();
        line.match_indices([':', '(']).any(|(at, _)| {
            let (label, why) = line.split_at(at);
            starts_error(label) && in_error(why, port)
        })
    };
    told(reply) || reply.get(message..).is_some_and(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_is_a_lost_connection_only_when_it_says_so_and_names_no_other_address() {
        for text in [
            "API Error: <urlopen error [Errno 61] Connection refused>",
            "stream disconnected: error sending request for url (http://127.0.0.1:4000/v1/x)",
            "connect ECONNREFUSED 127.0.0.1:4000",
            "localhost:4000: Connection reset by peer",
            "Failed to connect to 127.0.0.1 port 4000 after 0 ms",
            "Internal error\nRequest timed out.",
            "connect ECONNREFUSED ::ffff:127.0.0.1:4000",
            "read tcp 127.0.0.1:51234->127.0.0.1:4000: read: connection reset by peer",
            "Error: fetch failed { code: 'ECONNREFUSED', address: '127.0.0.1', port: 4000 }",
            "connection to server at \"127.0.0.1\", port 4000 failed: Connection refused",
            "error sending request for url (http://127.0.0.1:4000/v1/models/m-1.5:80)",
            "API Error: Connection error. (os error 61)",
            "Unable to connect to API (ECONNREFUSED)",
            "socket hang up\n at Socket.end (node:_http_client:524:23)\n at file:///x/a.js:1:2",
        ] {
            assert!(in_error(text, 4000), "{text}");
        }
        for text in [
            "invalid configuration: no such model",
            "Internal error",
            "unexpected status 400, url: http://127.0.0.1:4000/v1/x",
            "connect ECONNREFUSED 127.0.0.1:5432",
            "connect ECONNREFUSED [::1]:5432.",
            "error sending request for url (https://example.com/list)",
            "Failed to connect to 127.0.0.1 port 5432 after 0 ms",
            "Failed to connect to db.example port 4000 after 0 ms",
            "Failed to connect to db port 4000: Connection refused",
            "connect ECONNREFUSED db.example:5432",
            "connect ECONNREFUSED db:5432",
            "connect ECONNREFUSED db.example:4000",
            "connect ECONNREFUSED ::1:5432",
            "connect ECONNREFUSED ::1:4000",
            "connect ECONNREFUSED [::1]:4000",
            "connect ECONNREFUSED 127.0.0.2:4000",
            "connect ECONNREFUSED ::1:4000, connect ECONNREFUSED 127.0.0.1:4000",
            "error sending request for url (http://[::1]:4000/v1/x)",
            "error sending request for url (http://127.0.0.2:4000/v1/x)",
            "read tcp 127.0.0.1:51234->127.0.0.2:4000: read: connection reset by peer",
            "Failed to connect to ::1 port 4000 after 0 ms",
            "Failed to connect to 127.0.0.2 port 4000 after 0 ms",
            "Error: fetch failed { code: 'ECONNREFUSED', address: '::1', port: 4000 }",
            "connection refused 127.0.0.1:5432 (proxy http://127.0.0.1:4000)",
            "connection refused http://127.0.0.1:4000 (from https://example.com)",
            "read tcp 127.0.0.1:4000->10.0.0.1:5432: read: connection reset by peer",
            "Failed to connect to db.example: Connection refused",
            "Error: fetch failed { code: 'ECONNREFUSED', address: '127.0.0.1', port: 5432 }",
            "connection to server at \"127.0.0.1\", port 5432 failed: Connection refused",
            "connect ECONNREFUSED /var/run/db.sock",
            "[db.example:5432] connection refused",
            "",
        ] {
            assert!(!in_error(text, 4000), "{text}");
        }
    }

    #[test]
    fn a_reply_is_a_lost_connection_only_when_it_ends_in_the_error_itself() {
        let lost = |said: &str, more: &str| in_reply(&format!("{said}{more}"), said.len(), 4000);
        assert!(lost("", "API Error: Connection refused"));
        assert!(lost("", "API Error (Request timed out.)\n"));
        assert!(lost("I look at the file.", "API Error: Connection error."));
        assert!(lost("I look at the file", "API Error: Connection error."));
        assert!(lost(
            "First.\nAPI Error: Unable to ",
            "connect (ECONNREFUSED)"
        ));
        for answer in [
            "The server said connection refused; I fixed its port.",
            "API Error: Connection refused\nThat was the old log line. All tests pass.",
            "The cause of the old network error: connection refused",
            "API Error: 400 invalid configuration",
            "The log shows this (API Error: Connection refused)",
            "The log says: Error: Connection refused",
            "It printed \"API Error: Connection refused\"",
            "Error: connect ECONNREFUSED 127.0.0.1:5432",
            "",
        ] {
            assert!(!lost("", answer), "{answer}");
            assert!(!lost("Done. ", answer), "{answer}");
        }
    }
    #[test]
    fn an_error_right_after_a_sentence_of_the_same_message_is_found_without_its_start() {
        for said in [
            "I read the files.",
            "I read the files. ",
            "Now the tests:",
            "Done!",
        ] {
            let reply = format!("{said}API Error: Connection refused");
            assert!(in_reply(&reply, 0, 4000), "{reply}");
        }
        for reply in [
            "I read the files. The old Error: connection refused",
            "I read the files.API Error: 400 invalid configuration",
            "I read the files.API Error: connect ECONNREFUSED db.example:5432",
        ] {
            assert!(!in_reply(reply, 0, 4000), "{reply}");
        }
    }
}
