//! The `code.*` params and results, re-exported at the crate root.

use std::path::PathBuf;

/// One symbol of an outline: lines are 1-based and inclusive, `start` the first comment or attribute above it.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Symbol {
    /// What it is.
    pub kind: Kind,
    /// Its name: an identifier, an impl's `Trait for Type`, a heading's or table's text.
    pub name: String,
    /// Its first line.
    pub start: usize,
    /// Its last line.
    pub end: usize,
    /// How many symbols hold it.
    pub depth: usize,
}

/// A symbol's kind.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum Kind {
    /// A function or method.
    Fn,
    /// A struct or union.
    Struct,
    /// An enum.
    Enum,
    /// A trait.
    Trait,
    /// An impl block.
    Impl,
    /// A module or namespace.
    Mod,
    /// A constant or static.
    Const,
    /// A type alias.
    Type,
    /// A macro.
    Macro,
    /// A class.
    Class,
    /// An interface.
    Interface,
    /// A Markdown heading or a TOML table.
    Section,
    /// A line at column 0 with deeper lines under it, in a language shed has no rules for.
    Block,
}

/// A file's language, by its extension.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    serde(rename_all = "lowercase")
)]
pub enum Lang {
    /// `rs`.
    Rust,
    /// `ts tsx mts cts`.
    Typescript,
    /// `js jsx mjs cjs`.
    Javascript,
    /// `py pyi`.
    Python,
    /// `md markdown`.
    Markdown,
    /// `toml`.
    Toml,
    /// Anything else: blocks by indentation.
    Text,
}

/// `code.outline` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OutlineParams {
    /// The file.
    pub path: PathBuf,
    /// The machine it is on, over its held link.
    pub machine: Option<String>,
}

/// `code.outline` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OutlineResult {
    /// The file, as asked for.
    pub path: String,
    /// Its language.
    pub lang: Lang,
    /// Its lines.
    pub lines: usize,
    /// Its symbols in file order.
    pub symbols: Vec<Symbol>,
}

/// `code.grep` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the wire shape: one flag per grep option"
)]
pub struct GrepParams {
    /// A folder or one file.
    pub root: PathBuf,
    /// A pattern in the `regex` crate's syntax with ASCII `\d \w \s \b`, or plain text with `fixed`.
    pub pattern: String,
    /// The pattern is plain text.
    #[cfg_attr(feature = "schema", serde(default))]
    pub fixed: bool,
    /// Letters match in either case.
    #[cfg_attr(feature = "schema", serde(default))]
    pub ignore_case: bool,
    /// A match starts and ends at a word boundary.
    #[cfg_attr(feature = "schema", serde(default))]
    pub word: bool,
    /// Per-file counts only: no lines, no outline.
    #[cfg_attr(feature = "schema", serde(default))]
    pub count: bool,
    /// Also dot files and dot folders, never `.git`.
    #[cfg_attr(feature = "schema", serde(default))]
    pub hidden: bool,
    /// `*.rs` keeps, `!tests/` drops, in `.gitignore` syntax: a brace is plain, an empty one is skipped.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub glob: Vec<String>,
    /// The machine it is on, over its held link.
    pub machine: Option<String>,
}

/// `code.grep` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GrepResult {
    /// The files with a match, in name order, paths relative to `root` with `/`.
    pub files: Vec<FileMatches>,
    /// Matched lines in all.
    pub matches: usize,
    /// Files read.
    pub searched: usize,
}

/// One file's matches.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FileMatches {
    /// Relative to `root`, with `/`.
    pub path: String,
    /// Its language.
    pub lang: Lang,
    /// Its matched lines.
    pub count: usize,
    /// The lines by the symbol that holds them; empty with `count`.
    pub groups: Vec<Group>,
}

/// Matched lines under one symbol.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Group {
    /// The symbols around the lines, outermost first; empty at top level.
    pub scope: Vec<Symbol>,
    /// The lines, in file order.
    pub lines: Vec<GrepLine>,
}

/// One matched line.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GrepLine {
    /// 1-based.
    pub n: usize,
    /// The line as it is in the file, without its line end.
    pub text: String,
    /// `text` is only the line's first 4,096 bytes.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub clipped: bool,
    /// With `clipped`, the line's full length in bytes.
    pub length: Option<usize>,
}

/// `code.find` params.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Default, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FindParams {
    /// A folder or one file.
    pub root: PathBuf,
    /// Words; a file is ranked by how many of them it answers, and where.
    pub query: String,
    /// How many files to return: default 10, at most 50.
    pub top: Option<usize>,
    /// Also dot files and dot folders, never `.git`.
    #[cfg_attr(feature = "schema", serde(default))]
    pub hidden: bool,
    /// `*.rs` keeps, `!tests/` drops, in `.gitignore` syntax: a brace is plain, an empty one is skipped.
    #[cfg_attr(
        feature = "schema",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub glob: Vec<String>,
    /// The machine it is on, over its held link.
    pub machine: Option<String>,
}

/// `code.find` result.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FindResult {
    /// The best files, best first, ties by path.
    pub files: Vec<Found>,
    /// Files that earned anything; `files` is the first `top` of them.
    pub total: usize,
    /// Files read.
    pub searched: usize,
}

/// One ranked file.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Found {
    /// Relative to `root`, with `/`.
    pub path: String,
    /// Its language.
    pub lang: Lang,
    /// Its lines.
    pub lines: usize,
    /// Its rank's score.
    pub score: u32,
    /// What earned it: `name is pattern`, `path has lane`, `lines: wait 89, output 6`, `a test`.
    pub why: Vec<String>,
    /// At most 5 symbols whose name holds a word, exact names first.
    pub symbols: Vec<Symbol>,
}

/// A span of lines, 1-based and inclusive.
#[cfg_attr(false, record)]
#[derive(Debug, Clone, PartialEq, Copy, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Span {
    /// The first line.
    pub start: usize,
    /// The last line.
    pub end: usize,
}

impl Kind {
    /// The wire name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Fn => "fn",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Trait => "trait",
            Self::Impl => "impl",
            Self::Mod => "mod",
            Self::Const => "const",
            Self::Type => "type",
            Self::Macro => "macro",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Section => "section",
            Self::Block => "block",
        }
    }
}

impl Lang {
    /// The wire name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Typescript => "typescript",
            Self::Javascript => "javascript",
            Self::Python => "python",
            Self::Markdown => "markdown",
            Self::Toml => "toml",
            Self::Text => "text",
        }
    }
}

shed_record::tables!("code");

#[cfg(test)]
mod tests {
    use super::{Kind, Lang};

    fn wire<T: serde::Serialize>(value: T) -> String {
        serde_json::to_value(value)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn every_name_is_its_wire_value() {
        let kinds = [
            Kind::Fn,
            Kind::Struct,
            Kind::Enum,
            Kind::Trait,
            Kind::Impl,
            Kind::Mod,
            Kind::Const,
            Kind::Type,
            Kind::Macro,
            Kind::Class,
            Kind::Interface,
            Kind::Section,
            Kind::Block,
        ];
        for kind in kinds {
            assert_eq!(kind.name(), wire(kind));
        }
        let langs = [
            Lang::Rust,
            Lang::Typescript,
            Lang::Javascript,
            Lang::Python,
            Lang::Markdown,
            Lang::Toml,
            Lang::Text,
        ];
        for lang in langs {
            assert_eq!(lang.name(), wire(lang));
        }
    }
}
