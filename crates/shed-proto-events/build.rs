#[path = "build/collect.rs"]
mod collect;

fn kinds(dir: &str) -> Result<(String, Vec<String>), String> {
    let rows = collect::rows(dir, "rs").map_err(|e| format!("{dir}: {e}"))?;
    let (mut body, mut names) = (String::new(), Vec::new());
    for row in rows {
        let file = format!("{dir}/{}.rs", row.stem);
        let text = std::fs::read_to_string(&row.path).map_err(|e| format!("{file}: {e}"))?;
        let inner = text
            .strip_prefix("enum Kind {\n")
            .and_then(|t| t.trim_end().strip_suffix('}'))
            .ok_or_else(|| format!("{file}: not `enum Kind {{ … }}`"))?;
        let name = row.variant();
        let found = inner.lines().any(|l| {
            l.strip_prefix("    ")
                .and_then(|l| l.strip_prefix(name.as_str()))
                .is_some_and(|rest| [",", " {", "("].iter().any(|p| rest.starts_with(p)))
        });
        if !found {
            return Err(format!("{file}: no variant `{name}`"));
        }
        body.push_str(inner);
        names.push(format!("Self::{name} {{ .. }}"));
    }
    Ok((body, names))
}

fn events() -> Result<String, String> {
    let (server, _) = kinds("src/events/server")?;
    let (acp, names) = kinds("src/events/acp")?;
    Ok(format!(
        "/// What an [`Event`] reports; the `event` field names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = \"schema\", derive(JsonSchema))]
#[serde(tag = \"event\", rename_all = \"snake_case\")]
pub enum EventKind {{
{server}{acp}}}

impl EventKind {{
    /// One of the ACP events `emit` takes.
    #[must_use]
    pub fn is_acp(&self) -> bool {{
        matches!(self, {names})
    }}
}}
",
        names = names.join(" | "),
    ))
}

fn main() -> Result<(), String> {
    collect::write("event_kinds.rs", &events()?).map_err(|e| e.to_string())
}
