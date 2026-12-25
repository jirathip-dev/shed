#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde_json::{Map, Number, Value};
use shed_record::Record;

/// A form an ACP agent put to a person (`elicitation/create`), which `acp.answer` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Question {
    /// Its id, unique among the lane's forms, which `acp.answer`'s `request` names.
    pub id: String,
    /// What the agent asks.
    pub message: String,
    /// The form's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The form's description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The id of the tool call that asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call: Option<String>,
    /// The fields, in the agent's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<QuestionField>,
}

/// One field of a [`Question`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct QuestionField {
    /// Its id: its key in `acp.answer`'s `content`.
    pub id: String,
    /// `text`, `number`, `integer`, `boolean`, `choice` (one of `options`) or `choices` (a list of them); with
    /// `schema`, the agent's own word for a type shed does not know.
    pub kind: String,
    /// Its label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What it asks for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether an accepted answer must have it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// The choices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<QuestionOption>,
    /// The value to show first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// The least: a number's value, a text's characters or how many `choices`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<Number>,
    /// The most, counted as `min` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<Number>,
    /// A text's pattern, which the agent checks, not shed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// A text's format, e.g. `email`, `uri`, `date` or `date-time`, which the agent checks, not shed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// The agent's `_meta` for the field, unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
    /// Only for a type shed does not know: the field as the agent sent it. An answer's value goes on unchecked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
}

/// One choice of a [`QuestionField`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct QuestionOption {
    /// What an answer sends for it.
    pub value: String,
    /// Its label.
    pub title: String,
    /// What it means.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// What a person does with a [`Question`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum AnswerAction {
    /// Send the `content`.
    Accept,
    /// Refuse to answer; the agent goes on without.
    Decline,
    /// Dismiss the form without a choice.
    Cancel,
}

impl AnswerAction {
    /// Its wire word, also the `outcome` of `question_closed`.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Decline => "decline",
            Self::Cancel => "cancel",
        }
    }
}

/// `acp.answer` params.
#[derive(Debug, Clone, PartialEq, Eq, Record)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct AnswerParams {
    /// The terminal's name.
    pub name: String,
    /// The `question`'s id; needed when more than one is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// Accept, decline or cancel.
    pub action: AnswerAction,
    /// With `accept`: each answered field's value by its id: a string, a number, a boolean or a list of strings.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub content: Map<String, Value>,
}

fn past(field: &QuestionField, size: f64) -> bool {
    let bound = |n: &Option<Number>| n.as_ref().and_then(Number::as_f64);
    bound(&field.min).is_some_and(|min| size < min)
        || bound(&field.max).is_some_and(|max| size > max)
}

fn count(n: usize) -> f64 {
    u32::try_from(n).map_or(f64::INFINITY, f64::from)
}

impl QuestionField {
    fn offers(&self, value: &Value) -> bool {
        value
            .as_str()
            .is_some_and(|v| self.options.iter().any(|o| o.value == v))
    }

    fn range(&self) -> String {
        let bound = |word: &str, n: &Option<Number>| n.as_ref().map(|n| format!("{word} {n}"));
        let ends = [bound("at least", &self.min), bound("at most", &self.max)];
        ends.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    fn check(&self, value: &Value) -> Result<(), String> {
        if self.schema.is_some() {
            return Ok(());
        }
        let offered = || {
            let all: Vec<_> = self.options.iter().map(|o| o.value.as_str()).collect();
            all.join(", ")
        };
        let (fits, size, takes) = match self.kind.as_str() {
            "number" => (value.is_number(), value.as_f64(), "a number".to_owned()),
            "integer" => (
                value.is_i64() || value.is_u64(),
                value.as_f64(),
                "a whole number".to_owned(),
            ),
            "boolean" => (value.is_boolean(), None, "true or false".to_owned()),
            "choice" => (self.offers(value), None, format!("one of {}", offered())),
            "choices" => {
                let picks = value.as_array();
                let fits = picks.is_some_and(|p| p.iter().all(|v| self.offers(v)));
                let size = picks.map(|p| count(p.len()));
                (fits, size, format!("a list of {}", offered()))
            }
            _ => {
                let size = value.as_str().map(|t| count(t.chars().count()));
                (value.is_string(), size, "a text".to_owned())
            }
        };
        if !fits {
            return Err(format!("field {} takes {takes}", self.id));
        }
        if size.is_some_and(|size| past(self, size)) {
            return Err(format!("field {} takes {}", self.id, self.range()));
        }
        Ok(())
    }
}

impl Question {
    /// Whether an accepted answer with `content` fits the fields, else why not; the reason never repeats a value.
    pub fn check(&self, content: &Map<String, Value>) -> Result<(), String> {
        let ids: Vec<_> = self.fields.iter().map(|f| f.id.as_str()).collect();
        if let Some(key) = content.keys().find(|k| !ids.contains(&k.as_str())) {
            return Err(format!("no field {key}; one of {}", ids.join(", ")));
        }
        for field in &self.fields {
            match content.get(&field.id) {
                Some(value) => field.check(value)?,
                None if field.required => return Err(format!("field {} is required", field.id)),
                None => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Question, QuestionField, QuestionOption};

    fn field(id: &str, kind: &str) -> QuestionField {
        let option = |value: &str| QuestionOption {
            value: value.to_owned(),
            ..QuestionOption::default()
        };
        QuestionField {
            id: id.to_owned(),
            kind: kind.to_owned(),
            options: vec![option("a"), option("b")],
            ..QuestionField::default()
        }
    }

    fn check(field: QuestionField, content: &Value) -> Result<(), String> {
        let question = Question {
            fields: vec![field],
            ..Question::default()
        };
        question.check(&content.as_object().cloned().unwrap_or_default())
    }

    #[test]
    fn each_kind_takes_its_own_values_and_a_refusal_never_repeats_one() {
        for (kind, good, bad) in [
            ("text", json!("secret"), json!(7)),
            ("number", json!(1.5), json!("secret")),
            ("integer", json!(-2), json!(1.5)),
            ("boolean", json!(false), json!("secret")),
            ("choice", json!("a"), json!("secret")),
            ("choices", json!(["a", "b"]), json!(["a", "secret"])),
        ] {
            assert_eq!(
                check(field("f", kind), &json!({"f": good})),
                Ok(()),
                "{kind}"
            );
            let why = check(field("f", kind), &json!({"f": bad})).unwrap_err();
            assert!(why.starts_with("field f takes "), "{why}");
            assert!(!why.contains("secret"), "{why}");
        }
    }

    #[test]
    fn bounds_and_required_fields_are_checked_and_an_unknown_type_is_not() {
        let bounded = |kind: &str| QuestionField {
            min: Some(2.into()),
            max: Some(3.into()),
            required: true,
            ..field("f", kind)
        };
        for (kind, low, fits) in [
            ("text", json!("é"), json!("éé")),
            ("integer", json!(1), json!(3)),
            ("choices", json!(["a"]), json!(["a", "b"])),
        ] {
            let why = check(bounded(kind), &json!({"f": low})).unwrap_err();
            assert_eq!(why, "field f takes at least 2, at most 3");
            assert_eq!(check(bounded(kind), &json!({"f": fits})), Ok(()));
        }
        let missing = check(bounded("text"), &json!({})).unwrap_err();
        assert_eq!(missing, "field f is required");
        let other = check(field("f", "text"), &json!({"g": 1})).unwrap_err();
        assert_eq!(other, "no field g; one of f");
        let unknown = QuestionField {
            schema: Some(json!({"type": "date-range"})),
            ..field("f", "date-range")
        };
        assert_eq!(check(unknown, &json!({"f": [1, 2]})), Ok(()));
    }
}
