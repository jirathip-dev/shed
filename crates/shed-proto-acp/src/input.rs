//! The prompt framing: what `send` types into an ACP bridge's terminal.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{AnswerAction, Setting};

/// One framed input to the bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Input {
    /// Start a turn (`session/prompt`).
    Prompt(String),
    /// Join the running turn (`_session/steering`), else start a turn; a `steer` event says which.
    Steer {
        /// The message.
        text: String,
        /// The sender's own name for it, which its `steer` event carries.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    /// Send these saved files with the next prompt or steered message.
    Attach(Vec<PathBuf>),
    /// Cancel the turn (`session/cancel`).
    Cancel,
    /// Switch to this model (`session/set_config_option`, the `model` option).
    Model(String),
    /// Switch to this mode (`session/set_mode`).
    Mode(String),
    /// Report under this terminal name from now on: a spare session taken by `run --warm`.
    Name(String),
    /// Change the effort or the policy: live, else (`restart`) by restarting the agent on the same session.
    Set {
        /// What to change.
        #[serde(flatten)]
        to: Setting,
        /// Restart the agent to make the change.
        #[serde(default)]
        restart: bool,
    },
    /// Move to this named account now, then follow `auto`: the owner's `account.use`.
    Account(String),
    /// Answer the open `question` with this id.
    Answer {
        /// The `question`'s id.
        request: String,
        /// Accept, decline or cancel.
        action: AnswerAction,
        /// With `accept`: each answered field's value by its id.
        #[serde(default, skip_serializing_if = "Map::is_empty")]
        content: Map<String, Value>,
    },
    /// Answer permission request `request` (else the oldest) with this option id or kind.
    #[serde(untagged)]
    Approve {
        /// The option id or kind.
        #[serde(rename = "approve")]
        option: String,
        /// The `approval_request`'s id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
}

/// What became of a message sent to join the running turn.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Default, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "snake_case")
)]
pub enum SteerOutcome {
    /// It joined the running turn.
    Joined,
    /// No turn could take it, so it started a turn of its own.
    NewTurn,
    /// It was not delivered, as far as shed knows, and shed does not send it again.
    #[default]
    Failed,
}

/// The bytes that deliver `input` to a bridge through its terminal: `RS`, the JSON, a newline.
///
/// `DEL` is written as `\u007f`: the bridge's line reader takes a raw one as a backspace.
#[must_use]
pub fn frame(input: &Input) -> String {
    let json = serde_json::to_string(input).unwrap_or_default();
    format!("\x1e{}\n", json.replace('\x7f', "\\u007f"))
}

/// The inputs in `text` when it is only whole frames (each `RS`, one JSON input, a newline), else `None`.
#[must_use]
pub fn unframe(text: &str) -> Option<Vec<Input>> {
    let lines = text.strip_suffix('\n')?;
    (lines.split('\n'))
        .map(|line| serde_json::from_str(line.strip_prefix('\x1e')?).ok())
        .collect()
}

shed_record::tables!("input");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_one_line_of_json() {
        let framed = frame(&Input::Prompt("a\nb".to_owned()));
        assert_eq!(framed, "\x1e{\"prompt\":\"a\\nb\"}\n");
        assert_eq!(frame(&Input::Cancel), "\x1e\"cancel\"\n");
        let approve = |request: Option<&str>| Input::Approve {
            option: "allow".to_owned(),
            request: request.map(str::to_owned),
        };
        let line = "{\"approve\":\"allow\",\"request\":\"7\"}";
        assert_eq!(frame(&approve(Some("7"))), format!("\x1e{line}\n"));
        let read = |l: &str| serde_json::from_str::<Input>(l).unwrap();
        assert_eq!(read(line), approve(Some("7")));
        assert_eq!(read("{\"approve\":\"allow\"}"), approve(None));
    }

    #[test]
    fn a_steered_message_is_a_frame_of_its_own() {
        let steer = |id: Option<&str>| Input::Steer {
            text: "a\nb".to_owned(),
            id: id.map(str::to_owned),
        };
        let framed = frame(&steer(Some("7")));
        assert_eq!(
            framed,
            "\x1e{\"steer\":{\"text\":\"a\\nb\",\"id\":\"7\"}}\n"
        );
        assert_eq!(unframe(&framed), Some(vec![steer(Some("7"))]));
        assert_eq!(unframe(&frame(&steer(None))), Some(vec![steer(None)]));
    }

    #[test]
    fn a_frame_escapes_del_and_reads_back() {
        let prompt = Input::Prompt("a\x7fb\nc".to_owned());
        let framed = frame(&prompt);
        assert_eq!(framed, "\x1e{\"prompt\":\"a\\u007fb\\nc\"}\n");
        assert!(!framed.contains('\x7f'));
        assert_eq!(unframe(&framed), Some(vec![prompt]));
    }

    #[test]
    fn unframe_takes_only_whole_frames() {
        let two = format!(
            "{}{}",
            frame(&Input::Cancel),
            frame(&Input::Mode("m".to_owned()))
        );
        assert_eq!(
            unframe(&two),
            Some(vec![Input::Cancel, Input::Mode("m".to_owned())])
        );
        for bad in [
            "\x1epartial",
            "\x1epartial\n",
            "\x1e\"cancel\"",
            "\x1e\"cancel\"\nnext\n",
            "plain\n",
            "",
        ] {
            assert_eq!(unframe(bad), None, "{bad:?}");
        }
    }
}
