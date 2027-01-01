impl shed_record::Record for Capabilities {
    const NAME: &'static str = "Capabilities";
    const KEYS: &'static [&'static str] = &["images", "audio", "embedded_context", "resume", "fork", "close", "steer", "mode", "effort", "model", "compact", "mcp", "mcp_http", "mcp_sse"];
    const FIELDS: usize = 14;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
        ),
        (
            ::core::option::Option<Option<bool>>,
            ::core::option::Option<Option<bool>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "images", map),
            1 => shed_record::fill(&mut slots.0.1, "audio", map),
            2 => shed_record::fill(&mut slots.0.2, "embedded_context", map),
            3 => shed_record::fill(&mut slots.0.3, "resume", map),
            4 => shed_record::fill(&mut slots.0.4, "fork", map),
            5 => shed_record::fill(&mut slots.0.5, "close", map),
            6 => shed_record::fill(&mut slots.0.6, "steer", map),
            7 => shed_record::fill(&mut slots.0.7, "mode", map),
            8 => shed_record::fill(&mut slots.0.8, "effort", map),
            9 => shed_record::fill(&mut slots.0.9, "model", map),
            10 => shed_record::fill(&mut slots.0.10, "compact", map),
            11 => shed_record::fill(&mut slots.0.11, "mcp", map),
            12 => shed_record::fill(&mut slots.1.0, "mcp_http", map),
            13 => shed_record::fill(&mut slots.1.1, "mcp_sse", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        let whole = Self::default();
        ::core::result::Result::Ok(Self {
            images: slots.0.0.unwrap_or(whole.images),
            audio: slots.0.1.unwrap_or(whole.audio),
            embedded_context: slots.0.2.unwrap_or(whole.embedded_context),
            resume: slots.0.3.unwrap_or(whole.resume),
            fork: slots.0.4.unwrap_or(whole.fork),
            close: slots.0.5.unwrap_or(whole.close),
            steer: slots.0.6.unwrap_or(whole.steer),
            mode: slots.0.7.unwrap_or(whole.mode),
            effort: slots.0.8.unwrap_or(whole.effort),
            model: slots.0.9.unwrap_or(whole.model),
            compact: slots.0.10.unwrap_or(whole.compact),
            mcp: slots.0.11.unwrap_or(whole.mcp),
            mcp_http: slots.1.0.unwrap_or(whole.mcp_http),
            mcp_sse: slots.1.1.unwrap_or(whole.mcp_sse),
        })
    }

    fn count(&self) -> usize {
        usize::from(self.images.is_some())
            + usize::from(self.audio.is_some())
            + usize::from(self.embedded_context.is_some())
            + usize::from(self.resume.is_some())
            + usize::from(self.fork.is_some())
            + usize::from(self.close.is_some())
            + usize::from(self.steer.is_some())
            + usize::from(self.mode.is_some())
            + usize::from(self.effort.is_some())
            + usize::from(self.model.is_some())
            + usize::from(self.compact.is_some())
            + usize::from(self.mcp.is_some())
            + usize::from(self.mcp_http.is_some())
            + usize::from(self.mcp_sse.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if self.images.is_some() {
            to.serialize_field("images", &self.images)?;
        }
        if self.audio.is_some() {
            to.serialize_field("audio", &self.audio)?;
        }
        if self.embedded_context.is_some() {
            to.serialize_field("embedded_context", &self.embedded_context)?;
        }
        if self.resume.is_some() {
            to.serialize_field("resume", &self.resume)?;
        }
        if self.fork.is_some() {
            to.serialize_field("fork", &self.fork)?;
        }
        if self.close.is_some() {
            to.serialize_field("close", &self.close)?;
        }
        if self.steer.is_some() {
            to.serialize_field("steer", &self.steer)?;
        }
        if self.mode.is_some() {
            to.serialize_field("mode", &self.mode)?;
        }
        if self.effort.is_some() {
            to.serialize_field("effort", &self.effort)?;
        }
        if self.model.is_some() {
            to.serialize_field("model", &self.model)?;
        }
        if self.compact.is_some() {
            to.serialize_field("compact", &self.compact)?;
        }
        if self.mcp.is_some() {
            to.serialize_field("mcp", &self.mcp)?;
        }
        if self.mcp_http.is_some() {
            to.serialize_field("mcp_http", &self.mcp_http)?;
        }
        if self.mcp_sse.is_some() {
            to.serialize_field("mcp_sse", &self.mcp_sse)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Capabilities: write, read);
