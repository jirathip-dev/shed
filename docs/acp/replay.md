# Recorded turns: replay fixtures

Shed's drivers are tested against fakes (`crates/shed/tests/it/agent`, `fake_stream.py`) and against
real turns that live CLIs produced. The real turns sit in `crates/shed/tests/fixtures/recorded/`, one file
per source and turn kind: `<source>-<kind>.jsonl`. The sources are `acp-claude` (claude-agent-acp),
`acp-codex` (codex-acp) and `stream-claude` (`claude -p` on the stream driver). The kinds are `plain`,
`tools`, `error` and `interrupted`.

Each file starts with a header line, `{"recorded": {"protocol", "kind", "prompt", "cli", "version"}}`, naming
the CLI and the version it came from. After it come the messages in order: `{"in": …}` for what shed's side
sent and `{"out": …}` for what the CLI wrote.

## What CI checks

`crates/shed/tests/it/acp/replay.rs` starts a shed server and runs each fixture as a lane. Its agent is
`crates/shed/tests/replay.py`, which answers each message shed sends with the lines recorded after it (a thread
stands in for it, see [CI](../ci.md)). The
lane runs through the real ACP or stream driver, under the real provider record (`claude-acp`, `codex-acp`).
The test sends the recorded prompt; on an `interrupted` turn it cancels after the first tool call. The
lane's events are then compared with `crates/shed/tests/golden/recorded/<source>-<kind>.events.jsonl`.
A second test fails when a source lacks a kind, when a header names no CLI or version, or when a fixture
holds a home path, a temp path, a host name, an email, a token or a UUID that is not a stand-in.

## Login failures

`crates/shed/tests/fixtures/signed-out/` holds what agents answered to an invalid login: `codex-expired`,
`codex-refused`, `gemini-none`, `gemini-key`, `opencode-key` and `pi-acp-key`. A test in
`crates/shed/tests/it/acp/login.rs` replays each under its real provider record, on an account of its own, and checks
the lane's `auth:` note and the account's mark. Every line of a built-in record's `auth_errors` comes
from one of them, and another test there checks that a reply quoting it ends its turn as usual and marks nothing.

Record one with the kind `signed-out` on a throwaway folder that holds a made-up login or key, never on an account in
use, and with `env -i` so that no real key is inherited:

```sh
env -i HOME=$T PATH="$PATH" CODEX_HOME=$T/codex scripts/record.py acp signed-out \
  crates/shed/tests/fixtures/signed-out/codex-refused.jsonl -- codex-acp
```

`gemini` and `antigravity-acp` with a Google login open a sign-in page in the browser instead of failing.

## When to re-record

Re-record when a CLI update changes its output, and then only that source. The signs are a lane or chat
that breaks against the new CLI, or a changelog entry about its stream or ACP messages. No job re-records
on a schedule.

## How to re-record

`scripts/record.py` runs by hand on a signed-in machine. It starts the CLI in a fresh scratch folder and
speaks to it as shed does, then writes the scrubbed fixture. Scrubbing maps the scratch folder to
`/home/user/project` and `$HOME` to `/home/user`. The user and host names become `user` and `host`,
UUIDs become numbered stand-ins, emails become `user@example.com` and tokens become `[token]`.

```sh
F=crates/shed/tests/fixtures/recorded
# claude, ACP (any kind; error: ANTHROPIC_MODEL=no-such-model)
ANTHROPIC_MODEL=claude-haiku-5-5 scripts/record.py acp tools $F/acp-claude-tools.jsonl -- claude-agent-acp
# codex, ACP (error: CODEX_HOME holding a link to ~/.codex/auth.json and config.toml `model = "no-such-model"`)
scripts/record.py acp tools $F/acp-codex-tools.jsonl -- codex-acp
# claude, stream (error: --model no-such-model)
scripts/record.py stream tools $F/stream-claude-tools.jsonl -- claude -p --input-format stream-json \
  --output-format stream-json --include-partial-messages --verbose --replay-user-messages \
  --permission-mode bypassPermissions --setting-sources "" --model claude-haiku-5-5 \
  --session-id "$(uuidgen | tr A-Z a-z)"
```

Then run `SHED_BLESS=1 cargo test -p shed-cli --test it acp::replay` to rewrite the goldens, and read their diff.
That diff is what the new CLI changed in shed's events: fix the driver or the provider record if a change
is wrong, and commit the fixture and golden together.

## Gaps

- Gemini (`gemini --acp`) has no recorded turns yet: the first recording needs a signed-in Gemini CLI.
  Record it with `scripts/record.py acp <kind> $F/acp-gemini-<kind>.jsonl -- gemini --acp` (error:
  `-m no-such-model`), then add `("acp-gemini", "gemini")` to the test's sources.
- Codex reports an unknown model as reply text and ends the turn `end_turn`, so its `error` fixture
  holds that turn as codex gives it, not a failed prompt.
