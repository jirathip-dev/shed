impl shed_record::Record for Symbol {
    const NAME: &'static str = "Symbol";
    const KEYS: &'static [&'static str] = &["kind", "name", "start", "end", "depth"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Kind>,
            ::core::option::Option<String>,
            ::core::option::Option<usize>,
            ::core::option::Option<usize>,
            ::core::option::Option<usize>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "kind", map),
            1 => shed_record::fill(&mut slots.0.1, "name", map),
            2 => shed_record::fill(&mut slots.0.2, "start", map),
            3 => shed_record::fill(&mut slots.0.3, "end", map),
            4 => shed_record::fill(&mut slots.0.4, "depth", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            kind: shed_record::need(slots.0.0, "kind")?,
            name: shed_record::need(slots.0.1, "name")?,
            start: shed_record::need(slots.0.2, "start")?,
            end: shed_record::need(slots.0.3, "end")?,
            depth: shed_record::need(slots.0.4, "depth")?,
        })
    }

    fn count(&self) -> usize {
        5
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("kind", &self.kind)?;
        to.serialize_field("name", &self.name)?;
        to.serialize_field("start", &self.start)?;
        to.serialize_field("end", &self.end)?;
        to.serialize_field("depth", &self.depth)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Symbol: write, read);

impl shed_record::Unit for Kind {
    const NAME: &'static str = "Kind";
    const WIRE: &'static [&'static str] = &["fn", "struct", "enum", "trait", "impl", "mod", "const", "type", "macro", "class", "interface", "section", "block"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Fn),
            1 => ::core::option::Option::Some(Self::Struct),
            2 => ::core::option::Option::Some(Self::Enum),
            3 => ::core::option::Option::Some(Self::Trait),
            4 => ::core::option::Option::Some(Self::Impl),
            5 => ::core::option::Option::Some(Self::Mod),
            6 => ::core::option::Option::Some(Self::Const),
            7 => ::core::option::Option::Some(Self::Type),
            8 => ::core::option::Option::Some(Self::Macro),
            9 => ::core::option::Option::Some(Self::Class),
            10 => ::core::option::Option::Some(Self::Interface),
            11 => ::core::option::Option::Some(Self::Section),
            12 => ::core::option::Option::Some(Self::Block),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Fn => (0, "fn"),
            Self::Struct => (1, "struct"),
            Self::Enum => (2, "enum"),
            Self::Trait => (3, "trait"),
            Self::Impl => (4, "impl"),
            Self::Mod => (5, "mod"),
            Self::Const => (6, "const"),
            Self::Type => (7, "type"),
            Self::Macro => (8, "macro"),
            Self::Class => (9, "class"),
            Self::Interface => (10, "interface"),
            Self::Section => (11, "section"),
            Self::Block => (12, "block"),
        }
    }
}
shed_record::codec!(Kind: write_unit, read_unit);

impl shed_record::Unit for Lang {
    const NAME: &'static str = "Lang";
    const WIRE: &'static [&'static str] = &["rust", "typescript", "javascript", "python", "markdown", "toml", "text"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Rust),
            1 => ::core::option::Option::Some(Self::Typescript),
            2 => ::core::option::Option::Some(Self::Javascript),
            3 => ::core::option::Option::Some(Self::Python),
            4 => ::core::option::Option::Some(Self::Markdown),
            5 => ::core::option::Option::Some(Self::Toml),
            6 => ::core::option::Option::Some(Self::Text),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Rust => (0, "rust"),
            Self::Typescript => (1, "typescript"),
            Self::Javascript => (2, "javascript"),
            Self::Python => (3, "python"),
            Self::Markdown => (4, "markdown"),
            Self::Toml => (5, "toml"),
            Self::Text => (6, "text"),
        }
    }
}
shed_record::codec!(Lang: write_unit, read_unit);

impl shed_record::Record for OutlineParams {
    const NAME: &'static str = "OutlineParams";
    const KEYS: &'static [&'static str] = &["path", "machine"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<PathBuf>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "path", map),
            1 => shed_record::fill(&mut slots.0.1, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            path: shed_record::need(slots.0.0, "path")?,
            machine: shed_record::need(slots.0.1, "machine")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("path", &self.path)?;
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(OutlineParams: write, read);

impl shed_record::Record for OutlineResult {
    const NAME: &'static str = "OutlineResult";
    const KEYS: &'static [&'static str] = &["path", "lang", "lines", "symbols"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Lang>,
            ::core::option::Option<usize>,
            ::core::option::Option<Vec<Symbol>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "path", map),
            1 => shed_record::fill(&mut slots.0.1, "lang", map),
            2 => shed_record::fill(&mut slots.0.2, "lines", map),
            3 => shed_record::fill(&mut slots.0.3, "symbols", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            path: shed_record::need(slots.0.0, "path")?,
            lang: shed_record::need(slots.0.1, "lang")?,
            lines: shed_record::need(slots.0.2, "lines")?,
            symbols: shed_record::need(slots.0.3, "symbols")?,
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("path", &self.path)?;
        to.serialize_field("lang", &self.lang)?;
        to.serialize_field("lines", &self.lines)?;
        to.serialize_field("symbols", &self.symbols)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(OutlineResult: write, read);

impl shed_record::Record for GrepParams {
    const NAME: &'static str = "GrepParams";
    const KEYS: &'static [&'static str] = &["root", "pattern", "fixed", "ignore_case", "word", "count", "hidden", "glob", "machine"];
    const FIELDS: usize = 9;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<PathBuf>,
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "root", map),
            1 => shed_record::fill(&mut slots.0.1, "pattern", map),
            2 => shed_record::fill(&mut slots.0.2, "fixed", map),
            3 => shed_record::fill(&mut slots.0.3, "ignore_case", map),
            4 => shed_record::fill(&mut slots.0.4, "word", map),
            5 => shed_record::fill(&mut slots.0.5, "count", map),
            6 => shed_record::fill(&mut slots.0.6, "hidden", map),
            7 => shed_record::fill(&mut slots.0.7, "glob", map),
            8 => shed_record::fill(&mut slots.0.8, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            root: shed_record::need(slots.0.0, "root")?,
            pattern: shed_record::need(slots.0.1, "pattern")?,
            fixed: slots.0.2.unwrap_or_default(),
            ignore_case: slots.0.3.unwrap_or_default(),
            word: slots.0.4.unwrap_or_default(),
            count: slots.0.5.unwrap_or_default(),
            hidden: slots.0.6.unwrap_or_default(),
            glob: slots.0.7.unwrap_or_default(),
            machine: shed_record::need(slots.0.8, "machine")?,
        })
    }

    fn count(&self) -> usize {
        7
            + usize::from(!Vec::is_empty(&self.glob))
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("root", &self.root)?;
        to.serialize_field("pattern", &self.pattern)?;
        to.serialize_field("fixed", &self.fixed)?;
        to.serialize_field("ignore_case", &self.ignore_case)?;
        to.serialize_field("word", &self.word)?;
        to.serialize_field("count", &self.count)?;
        to.serialize_field("hidden", &self.hidden)?;
        if !Vec::is_empty(&self.glob) {
            to.serialize_field("glob", &self.glob)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(GrepParams: write, read);

impl shed_record::Record for GrepResult {
    const NAME: &'static str = "GrepResult";
    const KEYS: &'static [&'static str] = &["files", "matches", "searched"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Vec<FileMatches>>,
            ::core::option::Option<usize>,
            ::core::option::Option<usize>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "files", map),
            1 => shed_record::fill(&mut slots.0.1, "matches", map),
            2 => shed_record::fill(&mut slots.0.2, "searched", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            files: shed_record::need(slots.0.0, "files")?,
            matches: shed_record::need(slots.0.1, "matches")?,
            searched: shed_record::need(slots.0.2, "searched")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("files", &self.files)?;
        to.serialize_field("matches", &self.matches)?;
        to.serialize_field("searched", &self.searched)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(GrepResult: write, read);

impl shed_record::Record for FileMatches {
    const NAME: &'static str = "FileMatches";
    const KEYS: &'static [&'static str] = &["path", "lang", "count", "groups"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Lang>,
            ::core::option::Option<usize>,
            ::core::option::Option<Vec<Group>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "path", map),
            1 => shed_record::fill(&mut slots.0.1, "lang", map),
            2 => shed_record::fill(&mut slots.0.2, "count", map),
            3 => shed_record::fill(&mut slots.0.3, "groups", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            path: shed_record::need(slots.0.0, "path")?,
            lang: shed_record::need(slots.0.1, "lang")?,
            count: shed_record::need(slots.0.2, "count")?,
            groups: shed_record::need(slots.0.3, "groups")?,
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("path", &self.path)?;
        to.serialize_field("lang", &self.lang)?;
        to.serialize_field("count", &self.count)?;
        to.serialize_field("groups", &self.groups)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(FileMatches: write, read);

impl shed_record::Record for Group {
    const NAME: &'static str = "Group";
    const KEYS: &'static [&'static str] = &["scope", "lines"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Vec<Symbol>>,
            ::core::option::Option<Vec<GrepLine>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "scope", map),
            1 => shed_record::fill(&mut slots.0.1, "lines", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            scope: shed_record::need(slots.0.0, "scope")?,
            lines: shed_record::need(slots.0.1, "lines")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("scope", &self.scope)?;
        to.serialize_field("lines", &self.lines)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Group: write, read);

impl shed_record::Record for GrepLine {
    const NAME: &'static str = "GrepLine";
    const KEYS: &'static [&'static str] = &["n", "text", "clipped", "length"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<usize>,
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<usize>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "n", map),
            1 => shed_record::fill(&mut slots.0.1, "text", map),
            2 => shed_record::fill(&mut slots.0.2, "clipped", map),
            3 => shed_record::fill(&mut slots.0.3, "length", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            n: shed_record::need(slots.0.0, "n")?,
            text: shed_record::need(slots.0.1, "text")?,
            clipped: slots.0.2.unwrap_or_default(),
            length: shed_record::need(slots.0.3, "length")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(!std::ops::Not::not(&self.clipped))
            + usize::from(self.length.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("n", &self.n)?;
        to.serialize_field("text", &self.text)?;
        if !std::ops::Not::not(&self.clipped) {
            to.serialize_field("clipped", &self.clipped)?;
        }
        if self.length.is_some() {
            to.serialize_field("length", &self.length)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(GrepLine: write, read);

impl shed_record::Record for FindParams {
    const NAME: &'static str = "FindParams";
    const KEYS: &'static [&'static str] = &["root", "query", "top", "hidden", "glob", "machine"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<PathBuf>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<usize>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "root", map),
            1 => shed_record::fill(&mut slots.0.1, "query", map),
            2 => shed_record::fill(&mut slots.0.2, "top", map),
            3 => shed_record::fill(&mut slots.0.3, "hidden", map),
            4 => shed_record::fill(&mut slots.0.4, "glob", map),
            5 => shed_record::fill(&mut slots.0.5, "machine", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            root: shed_record::need(slots.0.0, "root")?,
            query: shed_record::need(slots.0.1, "query")?,
            top: shed_record::need(slots.0.2, "top")?,
            hidden: slots.0.3.unwrap_or_default(),
            glob: slots.0.4.unwrap_or_default(),
            machine: shed_record::need(slots.0.5, "machine")?,
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.top.is_some())
            + usize::from(!Vec::is_empty(&self.glob))
            + usize::from(self.machine.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("root", &self.root)?;
        to.serialize_field("query", &self.query)?;
        if self.top.is_some() {
            to.serialize_field("top", &self.top)?;
        }
        to.serialize_field("hidden", &self.hidden)?;
        if !Vec::is_empty(&self.glob) {
            to.serialize_field("glob", &self.glob)?;
        }
        if self.machine.is_some() {
            to.serialize_field("machine", &self.machine)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(FindParams: write, read);

impl shed_record::Record for FindResult {
    const NAME: &'static str = "FindResult";
    const KEYS: &'static [&'static str] = &["files", "total", "searched"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Vec<Found>>,
            ::core::option::Option<usize>,
            ::core::option::Option<usize>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "files", map),
            1 => shed_record::fill(&mut slots.0.1, "total", map),
            2 => shed_record::fill(&mut slots.0.2, "searched", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            files: shed_record::need(slots.0.0, "files")?,
            total: shed_record::need(slots.0.1, "total")?,
            searched: shed_record::need(slots.0.2, "searched")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("files", &self.files)?;
        to.serialize_field("total", &self.total)?;
        to.serialize_field("searched", &self.searched)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(FindResult: write, read);

impl shed_record::Record for Found {
    const NAME: &'static str = "Found";
    const KEYS: &'static [&'static str] = &["path", "lang", "lines", "score", "why", "symbols"];
    const FIELDS: usize = 6;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Lang>,
            ::core::option::Option<usize>,
            ::core::option::Option<u32>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Vec<Symbol>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "path", map),
            1 => shed_record::fill(&mut slots.0.1, "lang", map),
            2 => shed_record::fill(&mut slots.0.2, "lines", map),
            3 => shed_record::fill(&mut slots.0.3, "score", map),
            4 => shed_record::fill(&mut slots.0.4, "why", map),
            5 => shed_record::fill(&mut slots.0.5, "symbols", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            path: shed_record::need(slots.0.0, "path")?,
            lang: shed_record::need(slots.0.1, "lang")?,
            lines: shed_record::need(slots.0.2, "lines")?,
            score: shed_record::need(slots.0.3, "score")?,
            why: shed_record::need(slots.0.4, "why")?,
            symbols: shed_record::need(slots.0.5, "symbols")?,
        })
    }

    fn count(&self) -> usize {
        6
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("path", &self.path)?;
        to.serialize_field("lang", &self.lang)?;
        to.serialize_field("lines", &self.lines)?;
        to.serialize_field("score", &self.score)?;
        to.serialize_field("why", &self.why)?;
        to.serialize_field("symbols", &self.symbols)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Found: write, read);

impl shed_record::Record for Span {
    const NAME: &'static str = "Span";
    const KEYS: &'static [&'static str] = &["start", "end"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<usize>,
            ::core::option::Option<usize>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "start", map),
            1 => shed_record::fill(&mut slots.0.1, "end", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            start: shed_record::need(slots.0.0, "start")?,
            end: shed_record::need(slots.0.1, "end")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("start", &self.start)?;
        to.serialize_field("end", &self.end)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Span: write, read);
