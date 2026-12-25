use serde_json::{Map, Value};
use shed_proto::{DriverKind, Provider, Stream};

pub fn choose(
    record: &Provider,
    policy: &str,
    cmd: &[String],
    installed: Option<&[String]>,
    meta: Option<&Map<String, Value>>,
) -> Result<Vec<String>, String> {
    let stream = (record.stream.as_ref())
        .filter(|_| record.driver == DriverKind::Stream)
        .ok_or("the agent's record does not turn the stream driver on")?;
    let flags = (stream.policy.get(policy))
        .ok_or_else(|| format!("policy {policy} has no flags on the stream driver"))?;
    let cmd = (Some(cmd).filter(|c| !c.is_empty()).or(installed)).unwrap_or_default();
    let wrapper = wrapper(stream, cmd).ok_or("the command is not the agent's ACP adapter")?;
    let mut options = Vec::new();
    for (key, value) in meta.into_iter().flatten() {
        option(stream, key, value, &mut options)?;
    }
    Ok([wrapper, &stream.command, flags, &options].concat())
}

fn wrapper<'a>(stream: &Stream, cmd: &'a [String]) -> Option<&'a [String]> {
    let Some((last, before)) = cmd.split_last() else {
        return Some(&[]);
    };
    let adapter = stream.adapter.as_deref()?;
    if !last.contains(adapter) || last.contains(char::is_whitespace) {
        return None;
    }
    let launchers = (before.iter().rev()).take_while(|w| stream.launchers.contains(w));
    before.get(..before.len() - launchers.count())
}

fn option(stream: &Stream, at: &str, value: &Value, out: &mut Vec<String>) -> Result<(), String> {
    let inner = format!("{at}.");
    let flag = stream.meta.get(at).cloned();
    match (value, flag) {
        (Value::Object(map), _) if stream.meta.keys().any(|k| k.starts_with(&inner)) => {
            for (key, value) in map {
                option(stream, &format!("{inner}{key}"), value, out)?;
            }
        }
        (_, None) => {
            return Err(format!(
                "--meta option {at} has no flag on the stream driver"
            ));
        }
        (Value::Null | Value::Bool(false), _) => {}
        (Value::Bool(true), Some(flag)) => out.push(flag),
        (Value::String(text), Some(flag)) => out.extend([flag, text.clone()]),
        (Value::Array(list), Some(flag)) => {
            let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            out.extend([flag, list.iter().map(text).collect::<Vec<_>>().join(",")]);
        }
        (value, Some(flag)) => out.extend([flag, value.to_string()]),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use shed_proto::{DriverKind, Provider, Stream};

    use super::choose;

    fn words(text: &[&str]) -> Vec<String> {
        text.iter().map(|&w| w.to_owned()).collect()
    }

    fn record() -> Provider {
        let meta = [
            ("system", "--system"),
            ("system.append", "--append"),
            ("opts.sources", "--sources"),
            ("opts.strict", "--strict"),
            ("opts.loose", "--loose"),
            ("opts.settings", "--settings"),
            ("opts.turns", "--turns"),
        ];
        let stream = Stream {
            command: words(&["agent", "-p"]),
            adapter: Some("agent-acp".to_owned()),
            launchers: words(&["npx", "-y", "node"]),
            policy: [("allow".to_owned(), words(&["--yes"]))].into(),
            meta: meta.map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
            ..Stream::default()
        };
        Provider {
            driver: DriverKind::Stream,
            stream: Some(stream),
            ..Provider::default()
        }
    }

    fn chose(
        record: &Provider,
        policy: &str,
        cmd: &[&str],
        meta: &Value,
    ) -> Result<Vec<String>, String> {
        let meta = meta.as_object().filter(|m| !m.is_empty());
        choose(record, policy, &words(cmd), None, meta)
    }

    #[test]
    fn a_lane_stays_on_acp_for_each_reason_it_cannot_be_served_whole() {
        let off = Err("the agent's record does not turn the stream driver on".to_owned());
        let catalog = crate::providers::Catalog::built_in();
        assert!(catalog.iter().next().is_some());
        for record in catalog.iter().map(|e| &e.provider) {
            assert_eq!(
                chose(record, "allow", &[], &json!({})),
                off,
                "{}",
                record.id
            );
        }
        let no_table = Provider {
            stream: None,
            ..record()
        };
        assert_eq!(chose(&no_table, "allow", &[], &json!({})), off);
        let acp = Provider {
            driver: DriverKind::Acp,
            ..record()
        };
        assert_eq!(chose(&acp, "allow", &[], &json!({})), off);
        let ask = Err("policy ask has no flags on the stream driver".to_owned());
        assert_eq!(chose(&record(), "ask", &[], &json!({})), ask);
        let not_adapter = Err("the command is not the agent's ACP adapter".to_owned());
        for cmd in [
            &["other-acp"][..],
            &["npx", "-y", "agent-acp", "--debug"],
            &["sh", "-c", "exec agent-acp"],
        ] {
            assert_eq!(
                chose(&record(), "allow", cmd, &json!({})),
                not_adapter,
                "{cmd:?}"
            );
        }
        let unmapped = |path: &str| {
            Err(format!(
                "--meta option {path} has no flag on the stream driver"
            ))
        };
        assert_eq!(
            chose(&record(), "allow", &[], &json!({"other": true})),
            unmapped("other")
        );
        let inner = json!({"opts": {"strict": true, "unknown": 1}});
        assert_eq!(
            chose(&record(), "allow", &[], &inner),
            unmapped("opts.unknown")
        );
    }

    #[test]
    fn a_served_lane_keeps_the_wrapper_and_maps_each_option_by_its_type() {
        let cmd = ["env", "K=V", "npx", "-y", "agent-acp@1.2"];
        let meta = json!({
            "system": {"append": "be brief"},
            "opts": {"sources": ["project", "local"], "strict": true, "loose": false,
                "settings": {"a": 1}, "turns": 3}
        });
        let want = [
            "env",
            "K=V",
            "agent",
            "-p",
            "--yes",
            "--append",
            "be brief",
            "--sources",
            "project,local",
            "--strict",
            "--settings",
            "{\"a\":1}",
            "--turns",
            "3",
        ];
        assert_eq!(chose(&record(), "allow", &cmd, &meta), Ok(words(&want)));
        let system = json!({"system": "terse"});
        let want = ["agent", "-p", "--yes", "--system", "terse"];
        assert_eq!(chose(&record(), "allow", &[], &system), Ok(words(&want)));
        let installed = words(&["/agents/agent-acp/0.1.0/agent-acp"]);
        let got = choose(&record(), "allow", &[], Some(&installed), None);
        assert_eq!(got, Ok(words(&["agent", "-p", "--yes"])));
    }
}
