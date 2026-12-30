#[path = "build/collect.rs"]
mod collect;

fn provider() -> Result<String, String> {
    let mut fields = Vec::new();
    for r in collect::records("record", &["type", "serde"], &[])? {
        let ty = r
            .get("type")
            .ok_or_else(|| format!("{}: no `type`", r.file))?;
        if r.prose.is_empty() {
            return Err(format!("{}: no prose after the keys", r.file));
        }
        let key = r.file.trim_start_matches("record/").trim_end_matches(".md");
        let serde = r.get("serde").map(|s| format!("#[serde({s})]\n"));
        let (doc, serde) = (r.prose.join(" "), serde.unwrap_or_default());
        fields.push(format!("#[doc = {doc:?}]\n{serde}pub {key}: {ty},\n"));
    }
    Ok(format!(
        "/// What shed knows about one agent, as data: a built-in file, overridden key by key, or added, by a file of
/// the same name in `<config>/providers/` (`docs/acp/provider-records.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq, shed_record::Record)]
#[cfg_attr(feature = \"schema\", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Provider {{
{}}}
",
        fields.concat()
    ))
}

fn main() -> Result<(), String> {
    collect::write("record.rs", &provider()?).map_err(|e| e.to_string())
}
