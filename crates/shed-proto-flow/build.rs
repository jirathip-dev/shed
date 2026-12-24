#[path = "build/collect.rs"]
mod collect;
#[path = "build/flows.rs"]
mod flows;

use collect::{Record, arms, list, variants};

fn errors() -> Result<String, String> {
    let records = collect::records("errors", &["name", "code"], &["name", "code"])?;
    let mut coded = Vec::new();
    for r in records {
        let code = r.get("code").unwrap_or_default();
        let code: i64 = code
            .parse()
            .map_err(|e| format!("{}: `code: {code}`: {e}", r.file))?;
        coded.push((code, r));
    }
    coded.sort_by_key(|(code, _)| std::cmp::Reverse(*code));
    let records: Vec<Record> = coded.into_iter().map(|(_, r)| r).collect();
    Ok(format!(
        "/// The error codes: shed's own from -32000 down, then JSON-RPC's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {{
{variants}}}

impl ErrorCode {{
    /// Every code, in code order from -32000 down.
    pub const ALL: [Self; {n}] = [{all}];

    /// The numeric JSON-RPC code.
    #[must_use]
    pub fn code(self) -> i64 {{
        match self {{
{codes}        }}
    }}

    /// The name that starts the error message.
    #[must_use]
    pub fn name(self) -> &'static str {{
        match self {{
{names}        }}
    }}
}}
",
        variants = variants(&records, |r| r.prose.join(" ")),
        n = records.len(),
        all = list(&records, |_| true).replace(" |", ","),
        codes = arms(&records, |r| r.get("code").map(str::to_owned)),
        names = arms(&records, |r| r.get("name").map(|n| format!("{n:?}"))),
    ))
}

fn main() -> Result<(), String> {
    collect::write("errors.rs", &errors()?).map_err(|e| e.to_string())?;
    collect::rows("flows", "md").map_err(|e| format!("flows: {e}"))?;
    let tables = flows::load(std::path::Path::new("flows"))?;
    let modules: Vec<String> = tables.iter().map(flows::module).collect();
    collect::write("flows.rs", &modules.concat()).map_err(|e| e.to_string())
}
