use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// One file of a collected folder.
pub struct Row {
    /// Its name without the extension.
    pub stem: String,
    /// Its path from the crate's folder.
    pub file: String,
    /// What it holds.
    pub text: String,
}

impl Row {
    /// The `mod` line that names it from a file in `generated/`.
    #[must_use]
    pub fn module(&self) -> String {
        module(&self.stem, &self.file)
    }

    /// Its name as an enum's variant.
    #[must_use]
    pub fn variant(&self) -> String {
        camel(&self.stem)
    }
}

/// The `mod` line that names `file` from a file in `generated/`.
#[must_use]
pub fn module(name: &str, file: &str) -> String {
    format!("#[path = \"../{file}\"]\nmod {name};\n")
}

/// The files of `home`'s folder `dir` with this extension, by name.
pub fn rows(home: &Path, dir: &str, ext: &str) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for name in names(&home.join(dir))? {
        if let Some(stem) = name.strip_suffix(ext).and_then(|n| n.strip_suffix('.')) {
            let file = format!("{dir}/{name}");
            let text = fs::read_to_string(home.join(&file)).map_err(|e| format!("{file}: {e}"))?;
            rows.push(Row {
                stem: stem.to_owned(),
                file,
                text,
            });
        }
    }
    rows.sort_by(|a, b| a.stem.cmp(&b.stem));
    Ok(rows)
}

/// The names in a folder, sorted.
pub fn names(dir: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(dir).and_then(Iterator::collect::<Result<Vec<_>, _>>);
    let entries = entries.map_err(|e| format!("{}: {e}", dir.display()))?;
    let names = entries.iter().map(fs::DirEntry::file_name);
    let mut names: Vec<String> = names.map(|n| n.to_string_lossy().into_owned()).collect();
    names.sort();
    Ok(names)
}

/// `snake_case` as `CamelCase`.
#[must_use]
pub fn camel(stem: &str) -> String {
    let words = stem.split('_').map(|w| {
        let mut chars = w.chars();
        chars.next().map_or_else(String::new, |c| {
            c.to_uppercase().chain(chars).collect::<String>()
        })
    });
    words.collect()
}

/// A row that is `key: value` lines, a blank line and prose.
#[derive(Debug)]
pub struct Record {
    /// Its path from the crate's folder.
    pub file: String,
    /// Its name as an enum's variant.
    pub variant: String,
    /// The keys, with their values.
    pub keys: BTreeMap<String, String>,
    /// The prose, by line.
    pub prose: Vec<String>,
}

impl Record {
    /// The key's value.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys.get(key).map(String::as_str)
    }
}

/// The records in `home`'s folder `dir`, which know only `keys` and share no value of a `unique` one.
pub fn records(
    home: &Path,
    dir: &str,
    keys: &[&str],
    unique: &[&str],
) -> Result<Vec<Record>, String> {
    let rows = rows(home, dir, "md")?;
    let records = rows
        .iter()
        .map(|r| record(&r.file, &r.variant(), &r.text, keys));
    check(records.collect::<Result<_, _>>()?, unique)
}

/// One record from its text.
pub fn record(file: &str, variant: &str, text: &str, keys: &[&str]) -> Result<Record, String> {
    let (head, prose) = text.split_once("\n\n").unwrap_or((text, ""));
    let mut found = BTreeMap::new();
    for line in head.lines() {
        let (key, value) = line
            .split_once(": ")
            .ok_or_else(|| format!("{file}: `{line}` is no `key: value` line"))?;
        if !keys.contains(&key) {
            return Err(format!("{file}: unknown key `{key}`"));
        }
        if found
            .insert(key.to_owned(), value.trim().to_owned())
            .is_some()
        {
            return Err(format!("{file}: `{key}` given twice"));
        }
    }
    let prose: Vec<String> = prose.lines().map(|l| l.trim().to_owned()).collect();
    Ok(Record {
        file: file.to_owned(),
        variant: variant.to_owned(),
        keys: found,
        prose: prose.into_iter().filter(|l| !l.is_empty()).collect(),
    })
}

/// The records, unless one lacks a `unique` key or shares its value.
pub fn check(records: Vec<Record>, unique: &[&str]) -> Result<Vec<Record>, String> {
    for key in unique {
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for r in &records {
            let value = r
                .get(key)
                .ok_or_else(|| format!("{}: no `{key}`", r.file))?;
            if let Some(other) = seen.insert(value, &r.file) {
                return Err(format!("{}: `{key}: {value}` is {other}'s too", r.file));
            }
        }
    }
    Ok(records)
}

/// The arms of a `match self`, the variants with one body in one arm.
#[must_use]
pub fn arms(records: &[Record], arm: impl Fn(&Record) -> Option<String>) -> String {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for r in records {
        let Some(body) = arm(r) else { continue };
        let variant = format!("Self::{}", r.variant);
        match groups.iter_mut().find(|(b, _)| *b == body) {
            Some((_, variants)) => variants.push(variant),
            None => groups.push((body, vec![variant])),
        }
    }
    groups
        .into_iter()
        .map(|(body, variants)| format!("{} => {body},\n", variants.join(" | ")))
        .collect::<Vec<_>>()
        .concat()
}

/// The variants of an enum, each with its doc.
#[must_use]
pub fn variants(records: &[Record], doc: impl Fn(&Record) -> String) -> String {
    records
        .iter()
        .map(|r| format!("#[doc = {:?}]\n{},\n", doc(r), r.variant))
        .collect::<Vec<_>>()
        .concat()
}

/// The variants `keep` takes, as a pattern.
#[must_use]
pub fn list(records: &[Record], keep: impl Fn(&Record) -> bool) -> String {
    let names: Vec<String> = records
        .iter()
        .filter(|r| keep(r))
        .map(|r| format!("Self::{}", r.variant))
        .collect();
    names.join(" | ")
}
