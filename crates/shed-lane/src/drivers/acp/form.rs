use super::Acp;
use super::wire::FromAgent;
use crate::Heard;
use agent_client_protocol::v1::Responder;
use agent_client_protocol::{Error, JsonRpcMessage, JsonRpcRequest, UntypedMessage};
use serde_json::{Map, Number, Value, json};
use shed_proto::{AnswerAction, Question, QuestionField, QuestionOption};
use tokio::task::JoinHandle;

const CREATE: &str = "elicitation/create";

#[derive(Debug, Clone)]
pub(super) struct Form(pub(super) Value);

impl JsonRpcMessage for Form {
    fn matches_method(method: &str) -> bool {
        method == CREATE
    }

    fn method(&self) -> &str {
        CREATE
    }

    fn to_untyped_message(&self) -> Result<UntypedMessage, Error> {
        UntypedMessage::new(CREATE, &self.0)
    }

    fn parse_message(method: &str, params: &Value) -> Result<Self, Error> {
        if Self::matches_method(method) {
            Ok(Self(params.clone()))
        } else {
            Err(Error::method_not_found())
        }
    }
}

impl JsonRpcRequest for Form {
    type Response = Value;
}

pub(super) struct Open {
    id: String,
    asked: Responder<Value>,
    withdrawal: Withdrawal,
}

struct Withdrawal(JoinHandle<()>);

impl Drop for Withdrawal {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Open {
    fn answer(self, action: AnswerAction, content: Map<String, Value>) -> Result<(), String> {
        drop(self.withdrawal);
        let mut answer = json!({"action": action.word()});
        if action == AnswerAction::Accept
            && let Some(answer) = answer.as_object_mut()
        {
            answer.insert("content".to_owned(), content.into());
        }
        self.asked.respond(answer).map_err(|e| e.to_string())
    }
}

impl Acp {
    pub(super) fn form(&mut self, params: &Value, asked: Responder<Value>) -> Heard {
        let id = format!("q{}", self.launch.asked.saturating_add(1));
        let question = match read(id.clone(), params) {
            Ok(question) => question,
            Err(why) => {
                asked
                    .respond_with_error(Error::invalid_params().data(why.clone()))
                    .ok();
                return Heard::Note(format!("shed: refused a question: {why}"));
            }
        };
        self.launch.asked = self.launch.asked.saturating_add(1);
        let (cancellation, back) = (asked.cancellation(), self.back.clone());
        let of = id.clone();
        let withdrawal = Withdrawal(tokio::spawn(async move {
            cancellation.cancelled().await;
            back.send(FromAgent::Withdrawn(of)).ok();
        }));
        self.forms.push(Open {
            id,
            asked,
            withdrawal,
        });
        Heard::Question(question)
    }

    pub(super) fn close_form(
        &mut self,
        id: &str,
        action: AnswerAction,
        content: Map<String, Value>,
    ) -> Result<(), String> {
        match self.forms.iter().position(|f| f.id == id) {
            Some(at) => self.forms.remove(at).answer(action, content),
            None => Ok(()),
        }
    }

    pub(super) fn close_forms(&mut self) -> Result<(), String> {
        for form in std::mem::take(&mut self.forms) {
            form.answer(AnswerAction::Cancel, Map::new())?;
        }
        Ok(())
    }
}

fn text(of: &Value, key: &str) -> Option<String> {
    of.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn options(list: &Value) -> Option<Vec<QuestionOption>> {
    let one = |o: &Value| {
        let value = o.as_str().map(str::to_owned).or_else(|| text(o, "const"))?;
        Some(QuestionOption {
            title: text(o, "title").unwrap_or_else(|| value.clone()),
            description: text(o, "description"),
            value,
        })
    };
    list.as_array()?.iter().map(one).collect()
}

fn listed(schema: &Value) -> Option<&Value> {
    let mut lists = ["oneOf", "anyOf", "enum"].iter();
    lists.find_map(|k| schema.get(k).filter(|list| !list.is_null()))
}

fn field(id: &str, schema: &Value, required: bool) -> QuestionField {
    let word = schema.get("type").and_then(Value::as_str);
    let list = match word {
        Some("array") => schema.get("items").and_then(listed),
        Some("string") => listed(schema),
        _ => None,
    };
    let of = list.and_then(options);
    let (kind, least, most, known) = match (word, &of) {
        (Some("string"), None) if list.is_none() => ("text", "minLength", "maxLength", true),
        (Some("string"), Some(_)) => ("choice", "", "", true),
        (Some("array"), Some(_)) => ("choices", "minItems", "maxItems", true),
        (Some(word @ ("number" | "integer")), _) => (word, "minimum", "maximum", true),
        (Some("boolean"), _) => ("boolean", "", "", true),
        (word, _) => (word.unwrap_or("unknown"), "", "", false),
    };
    let bound = |key: &str| -> Option<Number> { schema.get(key)?.as_number().cloned() };
    QuestionField {
        id: id.to_owned(),
        kind: kind.to_owned(),
        title: text(schema, "title"),
        description: text(schema, "description"),
        required,
        options: of.unwrap_or_default(),
        default: schema.get("default").filter(|v| !v.is_null()).cloned(),
        min: bound(least),
        max: bound(most),
        pattern: text(schema, "pattern"),
        format: text(schema, "format"),
        meta: schema.get("_meta").filter(|v| !v.is_null()).cloned(),
        schema: (!known).then(|| schema.clone()),
    }
}

pub(super) fn read(id: String, params: &Value) -> Result<Question, String> {
    let mode = text(params, "mode").unwrap_or_else(|| "form".to_owned());
    if mode != "form" {
        return Err(format!("shed takes only forms, not the mode {mode:?}"));
    }
    let message = text(params, "message").ok_or("the form has no message")?;
    let form = (params.get("requestedSchema").filter(|s| s.is_object()))
        .ok_or("the form has no requestedSchema")?;
    let none = Map::new();
    let fields = match form.get("properties") {
        None | Some(Value::Null) => &none,
        Some(Value::Object(fields)) => fields,
        Some(_) => return Err("the form's properties are not an object".to_owned()),
    };
    let required = form.get("required").and_then(Value::as_array);
    let required = |id: &str| required.is_some_and(|r| r.iter().any(|k| k == id));
    let fields = fields.iter().map(|(id, f)| field(id, f, required(id)));
    Ok(Question {
        id,
        message,
        title: text(form, "title"),
        description: text(form, "description"),
        tool_call: text(params, "toolCallId"),
        fields: fields.collect(),
    })
}
