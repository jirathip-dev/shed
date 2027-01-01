impl shed_record::Record for Request {
    const NAME: &'static str = "Request";
    const KEYS: &'static [&'static str] = &["jsonrpc", "id", "method", "params"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<String>,
            ::core::option::Option<Value>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "jsonrpc", map),
            1 => shed_record::fill(&mut slots.0.1, "id", map),
            2 => shed_record::fill(&mut slots.0.2, "method", map),
            3 => shed_record::fill(&mut slots.0.3, "params", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            jsonrpc: shed_record::need(slots.0.0, "jsonrpc")?,
            id: slots.0.1.unwrap_or_default(),
            method: shed_record::need(slots.0.2, "method")?,
            params: slots.0.3.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        3
            + usize::from(self.id.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("jsonrpc", &self.jsonrpc)?;
        if self.id.is_some() {
            to.serialize_field("id", &self.id)?;
        }
        to.serialize_field("method", &self.method)?;
        to.serialize_field("params", &self.params)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Request: write, read);

impl shed_record::Record for Response {
    const NAME: &'static str = "Response";
    const KEYS: &'static [&'static str] = &["jsonrpc", "id", "result", "error"];
    const FIELDS: usize = 4;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Value>,
            ::core::option::Option<Option<Value>>,
            ::core::option::Option<Option<RpcError>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "jsonrpc", map),
            1 => shed_record::fill(&mut slots.0.1, "id", map),
            2 => shed_record::fill(&mut slots.0.2, "result", map),
            3 => shed_record::fill(&mut slots.0.3, "error", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            jsonrpc: shed_record::need(slots.0.0, "jsonrpc")?,
            id: shed_record::need(slots.0.1, "id")?,
            result: slots.0.2.unwrap_or_default(),
            error: slots.0.3.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.result.is_some())
            + usize::from(self.error.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("jsonrpc", &self.jsonrpc)?;
        to.serialize_field("id", &self.id)?;
        if self.result.is_some() {
            to.serialize_field("result", &self.result)?;
        }
        if self.error.is_some() {
            to.serialize_field("error", &self.error)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Response: write, read);

impl shed_record::Record for RpcError {
    const NAME: &'static str = "RpcError";
    const KEYS: &'static [&'static str] = &["code", "message", "data"];
    const FIELDS: usize = 3;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<i64>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<Box<serde_json::Value>>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "code", map),
            1 => shed_record::fill(&mut slots.0.1, "message", map),
            2 => shed_record::fill(&mut slots.0.2, "data", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            code: shed_record::need(slots.0.0, "code")?,
            message: shed_record::need(slots.0.1, "message")?,
            data: slots.0.2.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        2
            + usize::from(self.data.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("code", &self.code)?;
        to.serialize_field("message", &self.message)?;
        if self.data.is_some() {
            to.serialize_field("data", &self.data)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(RpcError: write, read);

impl shed_record::Record for Hello {
    const NAME: &'static str = "Hello";
    const KEYS: &'static [&'static str] = &["product", "version", "build", "protocol", "oldest", "tool", "client", "exe", "link"];
    const FIELDS: usize = 9;
    const DENY: bool = false;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<u32>,
            ::core::option::Option<Option<u32>>,
            ::core::option::Option<Option<crate::Tool>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<std::path::PathBuf>>,
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "product", map),
            1 => shed_record::fill(&mut slots.0.1, "version", map),
            2 => shed_record::fill(&mut slots.0.2, "build", map),
            3 => shed_record::fill(&mut slots.0.3, "protocol", map),
            4 => shed_record::fill(&mut slots.0.4, "oldest", map),
            5 => shed_record::fill(&mut slots.0.5, "tool", map),
            6 => shed_record::fill(&mut slots.0.6, "client", map),
            7 => shed_record::fill(&mut slots.0.7, "exe", map),
            8 => shed_record::fill(&mut slots.0.8, "link", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            product: slots.0.0.unwrap_or_default(),
            version: shed_record::need(slots.0.1, "version")?,
            build: slots.0.2.unwrap_or_default(),
            protocol: slots.0.3.unwrap_or_default(),
            oldest: slots.0.4.unwrap_or_default(),
            tool: slots.0.5.unwrap_or_default(),
            client: slots.0.6.unwrap_or_default(),
            exe: slots.0.7.unwrap_or_default(),
            link: slots.0.8.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.oldest.is_some())
            + usize::from(self.tool.is_some())
            + usize::from(self.client.is_some())
            + usize::from(self.exe.is_some())
            + usize::from(!std::ops::Not::not(&self.link))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("product", &self.product)?;
        to.serialize_field("version", &self.version)?;
        to.serialize_field("build", &self.build)?;
        to.serialize_field("protocol", &self.protocol)?;
        if self.oldest.is_some() {
            to.serialize_field("oldest", &self.oldest)?;
        }
        if self.tool.is_some() {
            to.serialize_field("tool", &self.tool)?;
        }
        if self.client.is_some() {
            to.serialize_field("client", &self.client)?;
        }
        if self.exe.is_some() {
            to.serialize_field("exe", &self.exe)?;
        }
        if !std::ops::Not::not(&self.link) {
            to.serialize_field("link", &self.link)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(Hello: write, read);
