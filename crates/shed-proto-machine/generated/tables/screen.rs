impl shed_record::Record for WatchParams {
    const NAME: &'static str = "WatchParams";
    const KEYS: &'static [&'static str] = &["terminal", "since"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<u64>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "terminal", map),
            1 => shed_record::fill(&mut slots.0.1, "since", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
            since: shed_record::need(slots.0.1, "since")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.since.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("terminal", &self.terminal)?;
        if self.since.is_some() {
            to.serialize_field("since", &self.since)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(WatchParams: write, read);

impl shed_record::Record for ScreenUpdate {
    const NAME: &'static str = "ScreenUpdate";
    const KEYS: &'static [&'static str] = &["seq", "full", "rows", "cols", "cursor", "scrollback", "lines"];
    const FIELDS: usize = 7;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<bool>,
            ::core::option::Option<u16>,
            ::core::option::Option<u16>,
            ::core::option::Option<[u16; 2]>,
            ::core::option::Option<usize>,
            ::core::option::Option<Vec<Line>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "seq", map),
            1 => shed_record::fill(&mut slots.0.1, "full", map),
            2 => shed_record::fill(&mut slots.0.2, "rows", map),
            3 => shed_record::fill(&mut slots.0.3, "cols", map),
            4 => shed_record::fill(&mut slots.0.4, "cursor", map),
            5 => shed_record::fill(&mut slots.0.5, "scrollback", map),
            6 => shed_record::fill(&mut slots.0.6, "lines", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            seq: shed_record::need(slots.0.0, "seq")?,
            full: shed_record::need(slots.0.1, "full")?,
            rows: shed_record::need(slots.0.2, "rows")?,
            cols: shed_record::need(slots.0.3, "cols")?,
            cursor: shed_record::need(slots.0.4, "cursor")?,
            scrollback: shed_record::need(slots.0.5, "scrollback")?,
            lines: shed_record::need(slots.0.6, "lines")?,
        })
    }

    fn count(&self) -> usize {
        7
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("seq", &self.seq)?;
        to.serialize_field("full", &self.full)?;
        to.serialize_field("rows", &self.rows)?;
        to.serialize_field("cols", &self.cols)?;
        to.serialize_field("cursor", &self.cursor)?;
        to.serialize_field("scrollback", &self.scrollback)?;
        to.serialize_field("lines", &self.lines)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ScreenUpdate: write, read);

impl shed_record::Record for Line {
    const NAME: &'static str = "Line";
    const KEYS: &'static [&'static str] = &["row", "runs"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u16>,
            ::core::option::Option<Vec<Run>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "row", map),
            1 => shed_record::fill(&mut slots.0.1, "runs", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            row: shed_record::need(slots.0.0, "row")?,
            runs: shed_record::need(slots.0.1, "runs")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("row", &self.row)?;
        to.serialize_field("runs", &self.runs)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Line: write, read);

impl shed_record::Record for Run {
    const NAME: &'static str = "Run";
    const KEYS: &'static [&'static str] = &["text", "fg", "bg", "bold", "italic", "underline", "inverse"];
    const FIELDS: usize = 7;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<Color>>,
            ::core::option::Option<Option<Color>>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "text", map),
            1 => shed_record::fill(&mut slots.0.1, "fg", map),
            2 => shed_record::fill(&mut slots.0.2, "bg", map),
            3 => shed_record::fill(&mut slots.0.3, "bold", map),
            4 => shed_record::fill(&mut slots.0.4, "italic", map),
            5 => shed_record::fill(&mut slots.0.5, "underline", map),
            6 => shed_record::fill(&mut slots.0.6, "inverse", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            text: shed_record::need(slots.0.0, "text")?,
            fg: shed_record::need(slots.0.1, "fg")?,
            bg: shed_record::need(slots.0.2, "bg")?,
            bold: shed_record::need(slots.0.3, "bold")?,
            italic: shed_record::need(slots.0.4, "italic")?,
            underline: shed_record::need(slots.0.5, "underline")?,
            inverse: shed_record::need(slots.0.6, "inverse")?,
        })
    }

    fn count(&self) -> usize {
        7
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("text", &self.text)?;
        to.serialize_field("fg", &self.fg)?;
        to.serialize_field("bg", &self.bg)?;
        to.serialize_field("bold", &self.bold)?;
        to.serialize_field("italic", &self.italic)?;
        to.serialize_field("underline", &self.underline)?;
        to.serialize_field("inverse", &self.inverse)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Run: write, read);

impl shed_record::Record for TerminalResizeParams {
    const NAME: &'static str = "TerminalResizeParams";
    const KEYS: &'static [&'static str] = &["terminal", "cols", "rows", "name"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<u16>,
            ::core::option::Option<u16>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 | 3 => shed_record::fill(&mut slots.0.0, "terminal", map),
            1 => shed_record::fill(&mut slots.0.1, "cols", map),
            2 => shed_record::fill(&mut slots.0.2, "rows", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
            cols: shed_record::need(slots.0.1, "cols")?,
            rows: shed_record::need(slots.0.2, "rows")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.terminal.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.terminal.is_some() {
            to.serialize_field("terminal", &self.terminal)?;
        }
        to.serialize_field("cols", &self.cols)?;
        to.serialize_field("rows", &self.rows)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(TerminalResizeParams: write, read);

impl shed_record::Record for TerminalParams {
    const NAME: &'static str = "TerminalParams";
    const KEYS: &'static [&'static str] = &["terminal"];
    const FIELDS: usize = 1;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "terminal", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            terminal: shed_record::need(slots.0.0, "terminal")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("terminal", &self.terminal)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(TerminalParams: write, read);
