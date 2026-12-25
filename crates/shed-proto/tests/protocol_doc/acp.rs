use serde_json::{Value, json, to_value};
use shed_proto::flow::Life;
use shed_proto::{
    AcpSession, AcpStats, AcpUsage, ApprovalOption, EmitParams, Event, EventKind, Question,
    QuestionField, QuestionOption, SessionRecord, Tokens, ToolOutput, TurnTime,
};

use crate::events::terminal_events;
use crate::terminal::info;

fn question() -> Question {
    let option = |value: &str| QuestionOption {
        value: value.into(),
        title: value.into(),
        description: None,
    };
    Question {
        id: "q1".into(),
        message: "Which color should the button be?".into(),
        title: None,
        description: None,
        tool_call: Some("call_2".into()),
        fields: vec![
            QuestionField {
                id: "color".into(),
                kind: "choice".into(),
                title: Some("Color".into()),
                required: true,
                options: vec![option("blue"), option("green")],
                ..QuestionField::default()
            },
            QuestionField {
                id: "color_note".into(),
                kind: "text".into(),
                title: Some("Other".into()),
                max: Some(200.into()),
                ..QuestionField::default()
            },
        ],
    }
}

fn session() -> AcpSession {
    AcpSession {
        id: "sess_1".into(),
        driver: "acp".into(),
        model: Some("opus".into()),
        models: vec![
            ["opus".into(), "Opus".into()],
            ["haiku".into(), "Haiku".into()],
        ],
        model_used: Some("claude-opus-5-6".into()),
        mode: Some("default".into()),
        modes: vec![
            [
                "default".into(),
                "Default".into(),
                "Ask before edits".into(),
            ],
            ["plan".into(), "Plan".into(), "Plan only, no edits".into()],
        ],
        effort: Some("high".into()),
        effort_live: false,
        policy: Some(shed_proto::Policy::Ask),
        policy_live: true,
        takes_questions: true,
        questions: vec![question()],
        mcp_servers: vec![
            serde_json::json!({"headers": [{"name": "Authorization", "value": "***"}],
            "name": "web", "type": "http", "url": "https://mcp.example/"}),
        ],
        commands: vec![["review".into(), "Review the diff".into(), "files".into()]],
        usage: Some(usage()),
        turn_ended: Some(1_763_337_600),
        cache_lifetime: Some(3600),
        cache_likely: Some("warm".into()),
        ready_ms: Some(2400),
        first_token_ms: Some(1800),
        stats: Some(AcpStats {
            turns: 3,
            turn: TurnTime {
                generating_ms: 2500,
                tools_ms: 6000,
                waiting_ms: 3000,
                output_rate: Some(20),
            },
            total: TurnTime {
                generating_ms: 9000,
                tools_ms: 21_000,
                waiting_ms: 3000,
                output_rate: Some(25),
            },
        }),
        capabilities: shed_proto::Capabilities {
            images: Some(true),
            resume: Some(true),
            model: Some(true),
            ..shed_proto::Capabilities::default()
        },
    }
}

pub(crate) fn session_record() -> SessionRecord {
    SessionRecord {
        id: "sess_1".into(),
        agent: "claude-acp".into(),
        cwd: "/work".into(),
        title: "Fix the failing test".into(),
        updated: 1_763_337_600,
        turns: 3,
        labels: [("issue".into(), "7".into())].into(),
        source: Some("shed-desktop".into()),
        transcript: Some("/run/shed/sessions/sess_1.jsonl".into()),
        tools: None,
        no_default_mcp: false,
    }
}

fn usage() -> AcpUsage {
    AcpUsage {
        used: Some(53_000),
        size: Some(200_000),
        cost: Some(json!({"amount": 0.045, "currency": "USD"})),
        turn: Some(Tokens {
            input: 100,
            cache_read: 900,
            cache_write: 1000,
            output: 50,
        }),
        total: Some(Tokens {
            input: 200,
            cache_read: 1800,
            cache_write: 2000,
            output: 100,
        }),
    }
}

pub(crate) fn events() -> Vec<Event> {
    terminal_events()
        .into_iter()
        .chain([
            EventKind::Turn {
                prompt: "Fix the failing test".into(),
                agent: Vec::new(),
            },
            EventKind::Text {
                text: "Looking at the test".into(),
                parent_call: None,
            },
            EventKind::ToolCall {
                id: "call_1".into(),
                title: "Edit src/lib.rs".into(),
                status: "pending".into(),
                kind: Some("edit".into()),
                locations: vec!["/work/src/lib.rs".into()],
                raw_input: Some(json!({"file_path": "/work/src/lib.rs"})),
                parent_call: None,
                exit_code: None,
                output: None,
            },
            EventKind::ToolCall {
                id: "call_2".into(),
                title: "cargo test".into(),
                status: "failed".into(),
                kind: Some("execute".into()),
                locations: Vec::new(),
                raw_input: None,
                parent_call: None,
                exit_code: Some(101),
                output: Some(ToolOutput {
                    text: "test result: FAILED. 11 passed; 1 failed".into(),
                    cut: Some(20_480),
                }),
            },
            EventKind::Plan {
                entries: vec![
                    json!({"content": "Fix the test", "priority": "high", "status": "in_progress"}),
                ],
                parent_call: None,
            },
            EventKind::Mode {
                mode: "default".into(),
            },
            EventKind::ApprovalRequest {
                id: "7".into(),
                tool: "Edit src/lib.rs".into(),
                options: vec![
                    ApprovalOption {
                        id: "allow".into(),
                        name: "Allow".into(),
                        kind: "allow_once".into(),
                    },
                    ApprovalOption {
                        id: "reject".into(),
                        name: "Reject".into(),
                        kind: "reject_once".into(),
                    },
                ],
                call: Some(json!({"toolCallId": "call_1", "kind": "edit",
                "locations": [{"path": "/work/src/lib.rs"}]})),
                parent_call: None,
            },
            EventKind::Approved {
                option: "allow".into(),
                by: Some("judge".into()),
                decision: Some("allow".into()),
                reason: Some("an edit inside the worktree".into()),
            },
            EventKind::Question(Box::new(question())),
            EventKind::QuestionClosed {
                id: "q1".into(),
                outcome: "accept".into(),
                fields: vec!["color".into()],
            },
            EventKind::Steer {
                prompt: "Keep the old name".into(),
                id: Some("m-7".into()),
                outcome: shed_proto::SteerOutcome::Joined,
                reason: None,
            },
            EventKind::Reply {
                text: "Fixed; all 12 tests pass.".into(),
                stop_reason: "end_turn".into(),
            },
            EventKind::Session(Box::new(session())),
            EventKind::Usage(usage()),
        ])
        .zip(1..)
        .map(|(kind, seq)| Event {
            seq,
            name: "build".into(),
            labels: info(Life::Running).labels,
            parent: Some("lead".into()),
            kind,
            replay: false,
        })
        .collect()
}

pub(crate) fn emit_params() -> Value {
    to_value(EmitParams {
        name: "agent".into(),
        kind: EventKind::Reply {
            text: "All 12 tests pass.".into(),
            stop_reason: "end_turn".into(),
        },
        replay: false,
    })
    .unwrap()
}

#[test]
fn emit_params_round_trip() {
    let p: EmitParams = serde_json::from_value(emit_params()).unwrap();
    assert_eq!(p.name, "agent");
    assert!(p.kind.is_acp());
}
