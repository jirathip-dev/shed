impl shed_record::Record for LsParams {
    const NAME: &'static str = "LsParams";
    const KEYS: &'static [&'static str] = &["labels", "parent"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "labels", map),
            1 => shed_record::fill(&mut slots.0.1, "parent", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            labels: slots.0.0.unwrap_or_default(),
            parent: shed_record::need(slots.0.1, "parent")?,
        })
    }

    fn count(&self) -> usize {
        1
            + usize::from(self.parent.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("labels", &self.labels)?;
        if self.parent.is_some() {
            to.serialize_field("parent", &self.parent)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(LsParams: write, read);

impl shed_record::Record for Target {
    const NAME: &'static str = "Target";
    const KEYS: &'static [&'static str] = &["name"];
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
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
        })
    }

    fn count(&self) -> usize {
        1
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Target: write, read);

impl shed_record::Record for ReadParams {
    const NAME: &'static str = "ReadParams";
    const KEYS: &'static [&'static str] = &["name", "lines", "history", "events", "before", "n", "since"];
    const FIELDS: usize = 7;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<usize>>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<Option<usize>>,
            ::core::option::Option<Option<Cursor>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "lines", map),
            2 => shed_record::fill(&mut slots.0.2, "history", map),
            3 => shed_record::fill(&mut slots.0.3, "events", map),
            4 => shed_record::fill(&mut slots.0.4, "before", map),
            5 => shed_record::fill(&mut slots.0.5, "n", map),
            6 => shed_record::fill(&mut slots.0.6, "since", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            lines: shed_record::need(slots.0.1, "lines")?,
            history: slots.0.2.unwrap_or_default(),
            events: slots.0.3.unwrap_or_default(),
            before: shed_record::need(slots.0.4, "before")?,
            n: shed_record::need(slots.0.5, "n")?,
            since: shed_record::need(slots.0.6, "since")?,
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.lines.is_some())
            + usize::from(!std::ops::Not::not(&self.events))
            + usize::from(self.before.is_some())
            + usize::from(self.n.is_some())
            + usize::from(self.since.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.lines.is_some() {
            to.serialize_field("lines", &self.lines)?;
        }
        to.serialize_field("history", &self.history)?;
        if !std::ops::Not::not(&self.events) {
            to.serialize_field("events", &self.events)?;
        }
        if self.before.is_some() {
            to.serialize_field("before", &self.before)?;
        }
        if self.n.is_some() {
            to.serialize_field("n", &self.n)?;
        }
        if self.since.is_some() {
            to.serialize_field("since", &self.since)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ReadParams: write, read);

impl shed_record::Record for Cursor {
    const NAME: &'static str = "Cursor";
    const KEYS: &'static [&'static str] = &["seq", "screen"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<u64>,
            ::core::option::Option<u32>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "seq", map),
            1 => shed_record::fill(&mut slots.0.1, "screen", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            seq: shed_record::need(slots.0.0, "seq")?,
            screen: shed_record::need(slots.0.1, "screen")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("seq", &self.seq)?;
        to.serialize_field("screen", &self.screen)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Cursor: write, read);

impl shed_record::Record for SendParams {
    const NAME: &'static str = "SendParams";
    const KEYS: &'static [&'static str] = &["name", "text", "no_enter", "no_paste", "draft_wait", "steer", "id", "attachments", "terminal"];
    const FIELDS: usize = 8;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<bool>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<u64>>,
            ::core::option::Option<bool>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 | 8 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "text", map),
            2 => shed_record::fill(&mut slots.0.2, "no_enter", map),
            3 => shed_record::fill(&mut slots.0.3, "no_paste", map),
            4 => shed_record::fill(&mut slots.0.4, "draft_wait", map),
            5 => shed_record::fill(&mut slots.0.5, "steer", map),
            6 => shed_record::fill(&mut slots.0.6, "id", map),
            7 => shed_record::fill(&mut slots.0.7, "attachments", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            text: shed_record::need(slots.0.1, "text")?,
            no_enter: slots.0.2.unwrap_or_default(),
            no_paste: slots.0.3.unwrap_or_default(),
            draft_wait: shed_record::need(slots.0.4, "draft_wait")?,
            steer: slots.0.5.unwrap_or_default(),
            id: shed_record::need(slots.0.6, "id")?,
            attachments: slots.0.7.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(!std::ops::Not::not(&self.no_enter))
            + usize::from(!std::ops::Not::not(&self.no_paste))
            + usize::from(self.draft_wait.is_some())
            + usize::from(!std::ops::Not::not(&self.steer))
            + usize::from(self.id.is_some())
            + usize::from(!Vec::is_empty(&self.attachments))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("text", &self.text)?;
        if !std::ops::Not::not(&self.no_enter) {
            to.serialize_field("no_enter", &self.no_enter)?;
        }
        if !std::ops::Not::not(&self.no_paste) {
            to.serialize_field("no_paste", &self.no_paste)?;
        }
        if self.draft_wait.is_some() {
            to.serialize_field("draft_wait", &self.draft_wait)?;
        }
        if !std::ops::Not::not(&self.steer) {
            to.serialize_field("steer", &self.steer)?;
        }
        if self.id.is_some() {
            to.serialize_field("id", &self.id)?;
        }
        if !Vec::is_empty(&self.attachments) {
            to.serialize_field("attachments", &self.attachments)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(SendParams: write, read);

impl shed_record::Record for UploadParams {
    const NAME: &'static str = "UploadParams";
    const KEYS: &'static [&'static str] = &["name", "file", "handle", "offset", "data"];
    const FIELDS: usize = 5;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<u64>,
            ::core::option::Option<Vec<u8>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "file", map),
            2 => shed_record::fill(&mut slots.0.2, "handle", map),
            3 => shed_record::fill(&mut slots.0.3, "offset", map),
            4 => shed_record::fill(&mut slots.0.4, "data", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            file: shed_record::need(slots.0.1, "file")?,
            handle: shed_record::need(slots.0.2, "handle")?,
            offset: slots.0.3.unwrap_or_default(),
            data: shed_record::need(slots.0.4, "data")?,
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.file.is_some())
            + usize::from(self.handle.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        if self.file.is_some() {
            to.serialize_field("file", &self.file)?;
        }
        if self.handle.is_some() {
            to.serialize_field("handle", &self.handle)?;
        }
        to.serialize_field("offset", &self.offset)?;
        to.serialize_field("data", &self.data)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(UploadParams: write, read);

impl shed_record::Record for Upload {
    const NAME: &'static str = "Upload";
    const KEYS: &'static [&'static str] = &["handle", "size"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "handle", map),
            1 => shed_record::fill(&mut slots.0.1, "size", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            handle: shed_record::need(slots.0.0, "handle")?,
            size: shed_record::need(slots.0.1, "size")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("handle", &self.handle)?;
        to.serialize_field("size", &self.size)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Upload: write, read);

impl shed_record::Record for KeysParams {
    const NAME: &'static str = "KeysParams";
    const KEYS: &'static [&'static str] = &["name", "keys", "terminal"];
    const FIELDS: usize = 2;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 | 2 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "keys", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            keys: shed_record::need(slots.0.1, "keys")?,
        })
    }

    fn count(&self) -> usize {
        2
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("keys", &self.keys)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(KeysParams: write, read);

impl shed_record::Record for ResizeParams {
    const NAME: &'static str = "ResizeParams";
    const KEYS: &'static [&'static str] = &["name", "rows", "cols"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "name", map),
            1 => shed_record::fill(&mut slots.0.1, "rows", map),
            2 => shed_record::fill(&mut slots.0.2, "cols", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            name: shed_record::need(slots.0.0, "name")?,
            rows: shed_record::need(slots.0.1, "rows")?,
            cols: shed_record::need(slots.0.2, "cols")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("name", &self.name)?;
        to.serialize_field("rows", &self.rows)?;
        to.serialize_field("cols", &self.cols)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ResizeParams: write, read);
