use serde::Serialize;

use crate::Name;

/// The longest description a folder takes: its caller's choice of two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Limit {
    Short,
    CrossAgent,
}

impl Limit {
    /// The limit in characters.
    #[must_use]
    pub const fn chars(self) -> usize {
        match self {
            Self::Short => 120,
            Self::CrossAgent => 1024,
        }
    }
}

/// Why a `SKILL.md` is not a skill; its `Display` is the message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Flaw {
    #[error("not a skill name")]
    FolderName,
    #[error("a link to nothing")]
    DeadLink,
    #[error(
        "no front matter: the file starts with a --- line, name: and description: lines, then ---"
    )]
    NoFrontMatter,
    #[error("no name: line")]
    NoName,
    #[error("its name: line says {says}, not its folder's name")]
    NameDiffers { says: String },
    #[error("no description")]
    NoDescription,
    #[error("the description is more than one line")]
    DescriptionLines,
    #[error("description is {chars} characters, at most {}", .limit.chars())]
    DescriptionLong { chars: usize, limit: Limit },
    #[error("over the {}-skill limit", crate::MAX)]
    OverLimit,
}

/// One valid skill: built only by [`Skill::new`] or [`Skill::parse`], so one over its limit cannot exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skill {
    name: Name,
    description: String,
    body: String,
}

/// What a listing gives of a skill: its whole description, never a body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// The skill's name.
    pub name: Name,
    /// One line on when to use it.
    pub description: String,
}

fn unquoted(value: &str) -> &str {
    let v = value.trim();
    ['"', '\'']
        .iter()
        .find_map(|q| v.strip_prefix(*q)?.strip_suffix(*q))
        .unwrap_or(v)
}

fn description(text: &str, limit: Limit) -> Result<String, Flaw> {
    let d = unquoted(text);
    if d.is_empty() {
        return Err(Flaw::NoDescription);
    }
    if d.contains('\n') || d.starts_with(['>', '|']) {
        return Err(Flaw::DescriptionLines);
    }
    let chars = d.chars().count();
    if chars > limit.chars() {
        return Err(Flaw::DescriptionLong { chars, limit });
    }
    Ok(d.to_owned())
}

impl Skill {
    /// A newly written skill: its description is held to [`Limit::Short`].
    pub fn new(name: Name, description: &str, body: &str) -> Result<Self, Flaw> {
        Ok(Self {
            name,
            description: self::description(description, Limit::Short)?,
            body: body.trim_end().to_owned(),
        })
    }

    /// A `SKILL.md`'s text, read under the limit of the folder it is in.
    pub fn parse(name: Name, text: &str, limit: Limit) -> Result<Self, Flaw> {
        let rest = text.strip_prefix("---\n").ok_or(Flaw::NoFrontMatter)?;
        let (head, body) = match rest.split_once("\n---\n") {
            Some(parts) => parts,
            None => (rest.strip_suffix("\n---").ok_or(Flaw::NoFrontMatter)?, ""),
        };
        let value = |key: &str| {
            head.lines()
                .filter(|l| !l.starts_with(char::is_whitespace))
                .filter_map(|l| l.split_once(':'))
                .find_map(|(k, v)| (k == key).then_some(v))
        };
        let says = unquoted(value("name").ok_or(Flaw::NoName)?);
        if says != name.as_ref() {
            return Err(Flaw::NameDiffers {
                says: says.to_owned(),
            });
        }
        let description = description(value("description").unwrap_or_default(), limit)?;
        Ok(Self {
            name,
            description,
            body: body.trim_end().to_owned(),
        })
    }

    /// Its file's text, as a folder writes it.
    #[must_use]
    pub fn file(&self) -> String {
        format!(
            "---\nname: {}\ndescription: {}\n---\n{}\n",
            self.name, self.description, self.body
        )
    }

    /// Its name, its folder's.
    #[must_use]
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// One line on when to use it.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The procedure, without the front matter.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }

    pub(crate) fn entry(&self) -> Entry {
        Entry {
            name: self.name.clone(),
            description: self.description.clone(),
        }
    }
}
