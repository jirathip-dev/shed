&[
    ("antigravity-acp", &[
        ("agent", include_str!("../providers/antigravity-acp/agent.toml")),
        ("calls", include_str!("../providers/antigravity-acp/calls.toml")),
        ("env", include_str!("../providers/antigravity-acp/env.toml")),
        ("execute", include_str!("../providers/antigravity-acp/execute.toml")),
        ("login", include_str!("../providers/antigravity-acp/login.toml")),
        ("proxy", include_str!("../providers/antigravity-acp/proxy.toml")),
        ("session", include_str!("../providers/antigravity-acp/session.toml")),
        ("usage", include_str!("../providers/antigravity-acp/usage.toml")),
    ]),
    ("claude", &[
        ("accounts", include_str!("../providers/claude/accounts.toml")),
        ("agent", include_str!("../providers/claude/agent.toml")),
        ("calls", include_str!("../providers/claude/calls.toml")),
        ("command_output", include_str!("../providers/claude/command_output.toml")),
        ("execute", include_str!("../providers/claude/execute.toml")),
        ("login_share", include_str!("../providers/claude/login_share.toml")),
        ("model_used", include_str!("../providers/claude/model_used.toml")),
        ("proxy", include_str!("../providers/claude/proxy.toml")),
        ("sandbox", include_str!("../providers/claude/sandbox.toml")),
        ("session", include_str!("../providers/claude/session.toml")),
        ("stale_lock", include_str!("../providers/claude/stale_lock.toml")),
        ("stream", include_str!("../providers/claude/stream.toml")),
        ("tokens", include_str!("../providers/claude/tokens.toml")),
    ]),
    ("codex", &[
        ("agent", include_str!("../providers/codex/agent.toml")),
        ("calls", include_str!("../providers/codex/calls.toml")),
        ("command_output", include_str!("../providers/codex/command_output.toml")),
        ("proxy", include_str!("../providers/codex/proxy.toml")),
        ("session", include_str!("../providers/codex/session.toml")),
    ]),
    ("copilot-365", &[
        ("agent", include_str!("../providers/copilot-365/agent.toml")),
    ]),
    ("deepseek", &[
        ("agent", include_str!("../providers/deepseek/agent.toml")),
    ]),
    ("gemini", &[
        ("agent", include_str!("../providers/gemini/agent.toml")),
    ]),
    ("opencode", &[
        ("agent", include_str!("../providers/opencode/agent.toml")),
    ]),
    ("pi-acp", &[
        ("agent", include_str!("../providers/pi-acp/agent.toml")),
    ]),
]
