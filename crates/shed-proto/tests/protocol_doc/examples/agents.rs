use serde_json::{Value, json, to_value};
use shed_proto::{Agent, AgentInfo, Cache, ExecuteKeys, Medians, Provider, Quota};

pub(crate) fn example() -> (Value, Value) {
    (json!({}), to_value(vec![agent_info()]).unwrap())
}

fn agent_info() -> AgentInfo {
    let strings = |s: &[&str]| s.iter().map(|&s| s.to_owned()).collect();
    let provider = Provider {
        id: "fake-acp".into(),
        agent: "fake".into(),
        auth_failures: strings(&["fake: login gone"]),
        limit: strings(&["fake: limit hit"]),
        resets: strings(&["back at "]),
        login: Some("fake login".into()),
        status: Some("fake login status".into()),
        logout: Some("fake logout".into()),
        config_dir_var: Some("FAKE_HOME".into()),
        install: Some("npm install -g fake-agent".into()),
        token_var: Some("FAKE_TOKEN".into()),
        models: vec![["fast".into(), "Fast".into()]],
        model_args: strings(&["--model", "{model}"]),
        effort_args: strings(&["--effort", "{effort}"]),
        efforts: strings(&["low", "high"]),
        quota: Some(Quota {
            path: strings(&["quota", "token_count"]),
            input: "inputTokens".into(),
            cache_read: "cachedInputTokens".into(),
            cache_write: "cachedWriteTokens".into(),
            output: "outputTokens".into(),
        }),
        cache: Some(Cache {
            plan: 3600,
            api: 300,
            api_vars: strings(&["FAKE_API_KEY"]),
        }),
        name: Some("Fake".into()),
        execute: Some(ExecuteKeys {
            command_keys: strings(&["command"]),
            cwd_keys: strings(&["cwd"]),
        }),
        ..Provider::default()
    };
    AgentInfo {
        id: "fake-acp".into(),
        name: Some("Fake".into()),
        icon: Some("https://example.com/fake.svg".into()),
        source: Some("/home/me/.config/shed/providers/fake.toml".into()),
        provider: Some(provider),
        installed: Some(Agent {
            id: "fake-acp".into(),
            version: "0.1.0".into(),
            distribution: "npx".into(),
            cmd: strings(&["npx", "-y", "fake-acp@0.1.0"]),
            name: Some("Fake Agent".into()),
            icon: Some("https://example.com/fake.svg".into()),
        }),
        medians: Some(Medians {
            sessions: 20,
            ready_ms: 2500,
            first_token_ms: 1900,
        }),
    }
}
