use std::collections::BTreeMap;

use shed_tools::{
    Cli, Kind, Missing, Ref, Refs, Server, Source, Tools, Version, Why, looks_like_a_key,
    masked_arg, masked_url, merge, parse, parse_mcp_json,
};

const KEY: &str = "sk0live0123456789abcdef0";

fn refs(pairs: &[(&str, Ref)]) -> Refs {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

fn plain(text: &str) -> Ref {
    Ref::Plain(text.to_owned())
}

fn stdio(args: &[&str], env: Refs) -> Source {
    Source::Stdio {
        command: "npx".to_owned(),
        args: args.iter().map(|&a| a.to_owned()).collect(),
        env,
    }
}

fn remotes(url: &str, headers: &Refs) -> [Source; 2] {
    [
        Source::Http {
            url: url.to_owned(),
            headers: headers.clone(),
        },
        Source::Sse {
            url: url.to_owned(),
            headers: headers.clone(),
        },
    ]
}

fn server(source: Source, tools: Option<&[&str]>) -> Server {
    Server {
        name: "s".to_owned(),
        source,
        tools: tools.map(|t| t.iter().map(|&t| t.to_owned()).collect()),
        keys: None,
    }
}

#[test]
fn a_key_is_24_or_more_word_characters_with_a_letter_and_a_digit() {
    assert_eq!(KEY.len(), 24);
    let bearer = format!("Bearer {KEY}");
    for (value, want) in [
        (KEY, true),
        (bearer.as_str(), true),
        ("sk-live_0123456789.abcdef", true),
        (&KEY[1..], false),
        ("Bearer k0123456789", false),
        ("abcdefghijklmnopqrstuvwxyz", false),
        ("01234567890123456789012345", false),
        ("sk0live0123456789/abcdef0", false),
        ("", false),
    ] {
        assert_eq!(looks_like_a_key(value), want, "{value:?}");
    }
}

#[test]
fn a_mask_hides_only_the_key_and_keeps_the_rest_of_the_text() {
    for (arg, want) in [
        (KEY.to_owned(), "***"),
        (format!("--token={KEY}"), "--token=***"),
        ("--port=80".to_owned(), "--port=80"),
        ("files".to_owned(), "files"),
    ] {
        assert_eq!(masked_arg(&arg), want);
    }
    for (url, want) in [
        (
            "https://user:pass@h.example/p".to_owned(),
            "https://***@h.example/p",
        ),
        ("https://a@b@h.example".to_owned(), "https://***@h.example"),
        (
            format!("https://h.example/p?a=1&key={KEY}&b=2#frag"),
            "https://h.example/p?a=1&key=***&b=2#frag",
        ),
        (
            format!("https://h.example?{KEY}&x"),
            "https://h.example?***&x",
        ),
        (
            "https://h.example/a@b?to=c@d#e".to_owned(),
            "https://h.example/a@b?to=c@d#e",
        ),
        (
            "https://h.example#at@x".to_owned(),
            "https://h.example#at@x",
        ),
        ("not a url".to_owned(), "not a url"),
    ] {
        assert_eq!(masked_url(&url), want);
    }
}

#[test]
fn every_kind_of_server_gives_its_refs_and_masks_its_own_place() {
    let named = refs(&[("A", Ref::Env("VAR".to_owned()))]);
    let bad = format!("https://h.example/?key={KEY}");
    let mut all = vec![stdio(&["--token", KEY], named.clone())];
    all.extend(remotes(&bad, &named));
    let masked = [
        stdio(&["--token", "***"], named.clone()),
        remotes("https://h.example/?key=***", &named)[0].clone(),
        remotes("https://h.example/?key=***", &named)[1].clone(),
    ];
    for ((source, masked), place) in all.iter_mut().zip(masked).zip(["args", "url", "url"]) {
        assert_eq!(source.refs(), &named);
        assert_eq!(source.credential(), Some(place));
        assert_eq!(source.masked(), masked);
        assert_eq!(
            (masked.credential(), masked.masked()),
            (None, masked.clone())
        );
        source.refs_mut().insert("B".to_owned(), plain("v"));
        assert_eq!(source.refs().len(), 2);
    }
}

#[test]
fn an_endpoint_needs_an_http_url_token_header_names_and_printable_values() {
    let none = Refs::new();
    assert_eq!(stdio(&["\n"], none.clone()).bad_endpoint(), None);
    let ok = refs(&[
        ("X-Api_Key!", plain("a b")),
        ("A1", Ref::Env("V".to_owned())),
    ]);
    for url in ["http://h.example/a", "https://h.example/?q=1"] {
        for source in remotes(url, &ok) {
            assert_eq!(source.bad_endpoint(), None, "{url}");
        }
    }
    for url in [
        "",
        "ws://h.example",
        "xhttp://h.example",
        "https://h.example/a b",
        "https://h.example/\u{7}",
        "http://h.example/\n",
    ] {
        for source in remotes(url, &none) {
            let want = format!("url {url:?} is not an http:// or https:// URL");
            assert_eq!(source.bad_endpoint(), Some(want));
        }
    }
    for name in ["", "a b", "a:b", "é", "a\n"] {
        for source in remotes("https://h.example", &refs(&[(name, plain("v"))])) {
            let want = format!("header name {name:?} is not an HTTP token");
            assert_eq!(source.bad_endpoint(), Some(want));
        }
    }
    let text = "a\r\nb".to_owned();
    for value in [
        Ref::Plain(text.clone()),
        Ref::Env(text.clone()),
        Ref::Secret(text),
    ] {
        for source in remotes("https://h.example", &refs(&[("H", value.clone())])) {
            let want = "header H holds a control character".to_owned();
            assert_eq!(source.bad_endpoint(), Some(want));
        }
    }
}

#[test]
fn a_server_names_keys_only_by_reference_and_allows_only_its_list() {
    let has_keys = |env: Refs| server(stdio(&[], env), None).has_keys();
    assert!(!has_keys(Refs::new()));
    assert!(!has_keys(refs(&[("A", plain("v"))])));
    assert!(has_keys(refs(&[
        ("A", plain("v")),
        ("B", Ref::Env("V".into()))
    ])));
    assert!(has_keys(refs(&[("A", Ref::Secret("S".into()))])));
    let allows = |tools: Option<&[&str]>, tool| server(stdio(&[], Refs::new()), tools).allows(tool);
    assert!(allows(None, "any"));
    assert!(allows(Some(&["read", "write"]), "write"));
    assert!(!allows(Some(&["read"]), "write") && !allows(Some(&[]), "read"));
}

#[test]
fn a_layer_replaces_a_cli_by_name_adds_the_rest_and_keeps_its_own_probe() {
    let cli = |name: &str, min: &str, probe: &[&str]| Cli {
        name: name.to_owned(),
        min: min.parse().ok(),
        probe: probe.iter().map(|&p| p.to_owned()).collect(),
    };
    let tools = |clis: Vec<Cli>| Tools {
        clis,
        ..Tools::default()
    };
    let base = tools(vec![cli("deno", "1.0", &[]), cli("jq", "1.6", &[])]);
    let deno = cli("deno", "2.0", &["deno", "-V"]);
    let layer = tools(vec![deno.clone(), cli("gh", "2.4", &[])]);
    let merged = merge(base, layer).clis;
    assert_eq!(
        merged,
        [deno.clone(), cli("jq", "1.6", &[]), cli("gh", "2.4", &[])]
    );
    assert_eq!(deno.probe(), ["deno", "-V"]);
    assert_eq!(merged[1].probe(), ["jq", "--version"]);
}

#[test]
fn what_is_missing_says_its_kind_name_and_why() {
    for (kind, why, want) in [
        (
            Kind::Server,
            Why::AgentTakesNone,
            "server x: the agent loads no MCP servers",
        ),
        (
            Kind::Server,
            Why::NoCommand,
            "server x: its command is not on PATH",
        ),
        (
            Kind::Server,
            Why::NoKey {
                key: "env:K".to_owned(),
            },
            "server x: nothing behind env:K",
        ),
        (Kind::Cli, Why::NotOnPath, "cli x: not on PATH"),
        (
            Kind::Cli,
            Why::TooOld {
                found: "1.9".to_owned(),
                min: "2.0".to_owned(),
            },
            "cli x: 1.9 is under 2.0",
        ),
        (
            Kind::Cli,
            Why::ProbeFailed { exit: -1 },
            "cli x: its version probe failed (exit -1)",
        ),
    ] {
        let name = "x".to_owned();
        assert_eq!(Missing { kind, name, why }.to_string(), want);
    }
}

#[test]
fn a_version_is_the_first_dotted_number_and_prints_as_it_was_written() {
    let found = |text: &str| Version::find(text).map(String::from);
    assert_eq!(found("v2.31.4-rc1").as_deref(), Some("2.31.4"));
    assert_eq!(found("jq 1.6.").as_deref(), Some("1.6"));
    assert_eq!(found("9").as_deref(), Some("9"));
    assert_eq!(found("1..2"), None);
    let v = |s: &str| s.parse::<Version>().ok();
    assert_eq!(v("1.0.0").map(String::from).as_deref(), Some("1.0.0"));
    assert!(v("1.0.1") > v("1") && v("0.0") == v("0") && v("1.10") > v("1.9"));
    for bad in ["", "1.", "1.x", "-1", "1 "] {
        let want = Err(format!("{bad:?} is not a dotted version (2.0, 10)"));
        assert_eq!(bad.parse::<Version>(), want);
    }
}

#[test]
fn an_mcp_file_gives_each_kind_of_server_and_refuses_a_mixed_one() {
    let read = |body: &str| parse_mcp_json(&format!(r#"{{"mcpServers": {{"s": {body}}}}}"#));
    let headers = refs(&[("A", Ref::Env("T".to_owned()))]);
    let [http, sse] = remotes("https://h.example", &headers);
    for (kind, want) in [("http", http), ("sse", sse)] {
        let body = format!(
            r#"{{"type": "{kind}", "url": "https://h.example", "headers": {{"A": "${{T}}"}}, "tools": ["a"]}}"#
        );
        let tools = read(&body).expect("parses");
        assert_eq!(tools.servers, [server(want, Some(&["a"]))]);
        assert!(tools.overrides.is_empty());
    }
    let typed = read(r#"{"type": "stdio", "command": "npx"}"#).expect("parses");
    assert_eq!(typed.servers, [server(stdio(&[], BTreeMap::new()), None)]);
    for body in [
        r#"{"command": "x", "url": "https://h.example"}"#,
        r#"{"url": "https://h.example"}"#,
        r#"{"type": "stdio", "url": "https://h.example"}"#,
        r#"{"type": "http", "command": "x"}"#,
        r#"{"command": 1}"#,
        "{}",
    ] {
        let why = read(body).expect_err(body).to_string();
        let want = ".mcp.json: server s is not a stdio, http or sse server";
        assert_eq!(why, want, "{body}");
    }
}

#[test]
fn a_ref_is_secret_or_env_with_a_name_and_nothing_else() {
    let mcp = r#"{"mcpServers": {"s": {"command": "x"}}}"#;
    let read = |value: &str| {
        let toml = format!("version = 1\n[[server]]\nname = \"s\"\nenv = {{ K = \"{value}\" }}\n");
        parse(&toml, mcp).map(|l| l.servers[0].0.source.refs()["K"].clone())
    };
    assert_eq!(read("env:V").expect("a ref"), Ref::Env("V".to_owned()));
    assert_eq!(
        read("secret:a:b").expect("a ref"),
        Ref::Secret("a:b".to_owned())
    );
    for bad in ["env:", "secret:", "plain:x", "V"] {
        let why = read(bad).expect_err(bad).to_string();
        assert!(why.ends_with("is not secret:NAME or env:NAME"), "{why}");
    }
}
