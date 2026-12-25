//! What a command printed, on its `tool_call` event.

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use shed_record::Record;

/// The end of what a command printed, at most 8 KiB of it, as its agent gives it: it may hold secrets and terminal
/// escapes. The line ends after the last line are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct ToolOutput {
    /// The text, from a character's start.
    pub text: String,
    /// The bytes shed left out before `text`; absent when it left out none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<u64>,
}

#[cfg(test)]
mod tests {
    use crate::EventKind;
    use serde_json::json;

    #[test]
    fn a_tool_calls_output_is_optional_and_says_only_a_real_cut() -> serde_json::Result<()> {
        for output in [json!({"text": "boom"}), json!({"text": "boom", "cut": 9})] {
            let sent = json!({"event": "tool_call", "id": "c", "title": "ls", "status": "failed",
                "output": output});
            let decoded: EventKind = serde_json::from_value(sent.clone())?;
            assert!(matches!(
                &decoded,
                EventKind::ToolCall { output: Some(o), .. } if o.text == "boom"
            ));
            assert_eq!(serde_json::to_value(&decoded)?, sent);
        }
        Ok(())
    }
}
