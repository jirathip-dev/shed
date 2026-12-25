use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::{Map, Value, json};
use shed_client::Calls as _;
use shed_host::lane::transcript::{asked, clean};
use shed_host::proto::{AnswerAction, AnswerParams, Question, QuestionField};
use shed_host::runner::ExitCode;

use crate::args::label;
use crate::cx::{Cx, On, stdin_bytes};

pub const ON: On = On::Link;

#[derive(clap::Args)]
pub struct Args {
    name: String,
    #[arg(value_name = "FIELD=VALUE", value_parser = label)]
    values: Vec<(String, String)>,
    #[arg(long, value_name = "ID")]
    request: Option<String>,
    #[arg(long, value_name = "FILE", conflicts_with = "values")]
    content: Option<PathBuf>,
    #[arg(long, conflicts_with_all = ["values", "content"])]
    decline: bool,
    #[arg(long, conflicts_with_all = ["values", "content", "decline"])]
    cancel: bool,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let name = cx.server.name(args.name);
    let client = cx.server.connect(None)?;
    let info = client.get(&name)?;
    if info.acp.is_none() {
        bail!("{name} is not an ACP terminal (shed run --acp)");
    }
    let mut open = info.session.map(|s| s.questions).unwrap_or_default();
    if let Some(id) = &args.request {
        open.retain(|q| q.id == *id);
    }
    let action = match (args.decline, args.cancel) {
        (true, _) => AnswerAction::Decline,
        (_, true) => AnswerAction::Cancel,
        _ => AnswerAction::Accept,
    };
    let content = match (&args.content, open.as_slice()) {
        (Some(file), _) => read(file)?,
        (None, _) if action != AnswerAction::Accept => Map::new(),
        (None, shown) if args.values.is_empty() && (args.request.is_none() || !shown.is_empty()) => {
            cx.print(&open, || {
                let forms = open.iter().map(|q| clean(&asked(q)) + "\n");
                forms.collect()
            })?;
            return Ok(ExitCode::SUCCESS);
        }
        (None, [question]) => values(question, args.values)?,
        (None, _) => Map::new(),
    };
    client.answer(&AnswerParams {
        name,
        request: args.request,
        action,
        content,
    })?;
    cx.print(&json!({}), String::new)?;
    Ok(ExitCode::SUCCESS)
}

fn read(file: &Path) -> anyhow::Result<Map<String, Value>> {
    let json = if file.as_os_str() == "-" {
        stdin_bytes()?
    } else {
        std::fs::read(file).with_context(|| file.display().to_string())?
    };
    serde_json::from_slice(&json).with_context(|| format!("{}: not a JSON object", file.display()))
}

fn values(
    question: &Question,
    given: Vec<(String, String)>,
) -> anyhow::Result<Map<String, Value>> {
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (field, text) in given {
        texts.entry(field).or_default().push(text);
    }
    let one = |(id, texts): (String, Vec<String>)| {
        let Some(field) = question.fields.iter().find(|f| f.id == id) else {
            let ids: Vec<_> = question.fields.iter().map(|f| f.id.as_str()).collect();
            bail!("no field {id}; one of {}", ids.join(", "));
        };
        let value = value(field, texts)?;
        Ok((id, value))
    };
    texts.into_iter().map(one).collect()
}

fn value(field: &QuestionField, texts: Vec<String>) -> anyhow::Result<Value> {
    let option = |text: String| {
        let named = field.options.iter().find(|o| o.title == text);
        let exact = field.options.iter().any(|o| o.value == text);
        named.filter(|_| !exact).map_or(text, |o| o.value.clone())
    };
    if field.schema.is_none() && field.kind == "choices" {
        return Ok(texts.into_iter().map(option).collect());
    }
    let [text] = <[String; 1]>::try_from(texts)
        .map_err(|_| anyhow::anyhow!("field {} takes one value", field.id))?;
    let parsed = || serde_json::from_str::<Value>(&text).ok();
    Ok(match (field.schema.is_some(), field.kind.as_str()) {
        (true, _) | (_, "number" | "integer" | "boolean") => parsed().unwrap_or(text.into()),
        (_, "choice") => option(text).into(),
        _ => text.into(),
    })
}
