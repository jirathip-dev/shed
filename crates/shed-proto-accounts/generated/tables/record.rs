impl shed_record::Record for StatusRead {
    const NAME: &'static str = "StatusRead";
    const KEYS: &'static [&'static str] = &["format", "signed_in", "who", "how"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<StatusFormat>,
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "format", map),
            1 => shed_record::fill(&mut slots.0.1, "signed_in", map),
            2 => shed_record::fill(&mut slots.0.2, "who", map),
            3 => shed_record::fill(&mut slots.0.3, "how", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            format: shed_record::need(slots.0.0, "format")?,
            signed_in: shed_record::need(slots.0.1, "signed_in")?,
            who: slots.0.2.unwrap_or_default(),
            how: slots.0.3.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("format", &self.format)?;
        to.serialize_field("signed_in", &self.signed_in)?;
        to.serialize_field("who", &self.who)?;
        to.serialize_field("how", &self.how)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(StatusRead: write, read);

impl shed_record::Unit for StatusFormat {
    const NAME: &'static str = "StatusFormat";
    const WIRE: &'static [&'static str] = &["json"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Json),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Json => (0, "json"),
        }
    }
}
shed_record::codec!(StatusFormat: write_unit, read_unit);

impl shed_record::Record for UsageProbe {
    const NAME: &'static str = "UsageProbe";
    const KEYS: &'static [&'static str] = &["command", "env", "unset", "fresh", "hold", "windows", "extra"];
    const FIELDS: usize = 7;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<u64>,
            ::core::option::Option<u64>,
            ::core::option::Option<Vec<WindowRead>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "command", map),
            1 => shed_record::fill(&mut slots.0.1, "env", map),
            2 => shed_record::fill(&mut slots.0.2, "unset", map),
            3 => shed_record::fill(&mut slots.0.3, "fresh", map),
            4 => shed_record::fill(&mut slots.0.4, "hold", map),
            5 => shed_record::fill(&mut slots.0.5, "windows", map),
            6 => shed_record::fill(&mut slots.0.6, "extra", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            command: shed_record::need(slots.0.0, "command")?,
            env: slots.0.1.unwrap_or_default(),
            unset: slots.0.2.unwrap_or_default(),
            fresh: shed_record::need(slots.0.3, "fresh")?,
            hold: shed_record::need(slots.0.4, "hold")?,
            windows: shed_record::need(slots.0.5, "windows")?,
            extra: slots.0.6.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        7
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("command", &self.command)?;
        to.serialize_field("env", &self.env)?;
        to.serialize_field("unset", &self.unset)?;
        to.serialize_field("fresh", &self.fresh)?;
        to.serialize_field("hold", &self.hold)?;
        to.serialize_field("windows", &self.windows)?;
        to.serialize_field("extra", &self.extra)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(UsageProbe: write, read);

impl shed_record::Record for WindowRead {
    const NAME: &'static str = "WindowRead";
    const KEYS: &'static [&'static str] = &["id", "line", "used", "resets"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "id", map),
            1 => shed_record::fill(&mut slots.0.1, "line", map),
            2 => shed_record::fill(&mut slots.0.2, "used", map),
            3 => shed_record::fill(&mut slots.0.3, "resets", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            id: shed_record::need(slots.0.0, "id")?,
            line: shed_record::need(slots.0.1, "line")?,
            used: shed_record::need(slots.0.2, "used")?,
            resets: shed_record::need(slots.0.3, "resets")?,
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("id", &self.id)?;
        to.serialize_field("line", &self.line)?;
        to.serialize_field("used", &self.used)?;
        to.serialize_field("resets", &self.resets)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(WindowRead: write, read);

impl shed_record::Record for BalanceProbe {
    const NAME: &'static str = "BalanceProbe";
    const KEYS: &'static [&'static str] = &["url", "auth", "currency", "total", "fresh"];
    const FIELDS: usize = 5;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Vec<Value>>,
            ::core::option::Option<Vec<Value>>,
            ::core::option::Option<u64>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "url", map),
            1 => shed_record::fill(&mut slots.0.1, "auth", map),
            2 => shed_record::fill(&mut slots.0.2, "currency", map),
            3 => shed_record::fill(&mut slots.0.3, "total", map),
            4 => shed_record::fill(&mut slots.0.4, "fresh", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            url: shed_record::need(slots.0.0, "url")?,
            auth: shed_record::need(slots.0.1, "auth")?,
            currency: shed_record::need(slots.0.2, "currency")?,
            total: shed_record::need(slots.0.3, "total")?,
            fresh: shed_record::need(slots.0.4, "fresh")?,
        })
    }

    fn count(&self) -> usize {
        5
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("url", &self.url)?;
        to.serialize_field("auth", &self.auth)?;
        to.serialize_field("currency", &self.currency)?;
        to.serialize_field("total", &self.total)?;
        to.serialize_field("fresh", &self.fresh)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(BalanceProbe: write, read);

impl shed_record::Record for TokenSetup {
    const NAME: &'static str = "TokenSetup";
    const KEYS: &'static [&'static str] = &["command", "prefix", "days"];
    const FIELDS: usize = 3;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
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
            0 => shed_record::fill(&mut slots.0.0, "command", map),
            1 => shed_record::fill(&mut slots.0.1, "prefix", map),
            2 => shed_record::fill(&mut slots.0.2, "days", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            command: shed_record::need(slots.0.0, "command")?,
            prefix: shed_record::need(slots.0.1, "prefix")?,
            days: shed_record::need(slots.0.2, "days")?,
        })
    }

    fn count(&self) -> usize {
        3
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("command", &self.command)?;
        to.serialize_field("prefix", &self.prefix)?;
        to.serialize_field("days", &self.days)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(TokenSetup: write, read);

impl shed_record::Record for RemoteLogin {
    const NAME: &'static str = "RemoteLogin";
    const KEYS: &'static [&'static str] = &["command", "link", "code", "answer"];
    const FIELDS: usize = 4;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Option<String>>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<LoginAnswer>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "command", map),
            1 => shed_record::fill(&mut slots.0.1, "link", map),
            2 => shed_record::fill(&mut slots.0.2, "code", map),
            3 => shed_record::fill(&mut slots.0.3, "answer", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            command: slots.0.0.unwrap_or_default(),
            link: shed_record::need(slots.0.1, "link")?,
            code: slots.0.2.unwrap_or_default(),
            answer: shed_record::need(slots.0.3, "answer")?,
        })
    }

    fn count(&self) -> usize {
        4
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("command", &self.command)?;
        to.serialize_field("link", &self.link)?;
        to.serialize_field("code", &self.code)?;
        to.serialize_field("answer", &self.answer)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(RemoteLogin: write, read);

impl shed_record::Unit for LoginAnswer {
    const NAME: &'static str = "LoginAnswer";
    const WIRE: &'static [&'static str] = &["paste", "callback", "none"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Paste),
            1 => ::core::option::Option::Some(Self::Callback),
            2 => ::core::option::Option::Some(Self::None),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Paste => (0, "paste"),
            Self::Callback => (1, "callback"),
            Self::None => (2, "none"),
        }
    }
}
shed_record::codec!(LoginAnswer: write_unit, read_unit);

impl shed_record::Unit for OAuthRefreshFormat {
    const NAME: &'static str = "OAuthRefreshFormat";
    const WIRE: &'static [&'static str] = &["form", "json"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Form),
            1 => ::core::option::Option::Some(Self::Json),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Form => (0, "form"),
            Self::Json => (1, "json"),
        }
    }
}
shed_record::codec!(OAuthRefreshFormat: write_unit, read_unit);

impl shed_record::Record for ProxyOAuth {
    const NAME: &'static str = "ProxyOAuth";
    const KEYS: &'static [&'static str] = &["file", "access_token", "refresh_token", "expires_at", "account_id", "account_id_header", "token_uri_pointer", "refresh_url", "client_id_pointer", "client_id", "client_secret_pointer", "refresh_format", "keychain"];
    const FIELDS: usize = 13;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<OAuthRefreshFormat>,
        ),
        (
            ::core::option::Option<bool>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "file", map),
            1 => shed_record::fill(&mut slots.0.1, "access_token", map),
            2 => shed_record::fill(&mut slots.0.2, "refresh_token", map),
            3 => shed_record::fill(&mut slots.0.3, "expires_at", map),
            4 => shed_record::fill(&mut slots.0.4, "account_id", map),
            5 => shed_record::fill(&mut slots.0.5, "account_id_header", map),
            6 => shed_record::fill(&mut slots.0.6, "token_uri_pointer", map),
            7 => shed_record::fill(&mut slots.0.7, "refresh_url", map),
            8 => shed_record::fill(&mut slots.0.8, "client_id_pointer", map),
            9 => shed_record::fill(&mut slots.0.9, "client_id", map),
            10 => shed_record::fill(&mut slots.0.10, "client_secret_pointer", map),
            11 => shed_record::fill(&mut slots.0.11, "refresh_format", map),
            12 => shed_record::fill(&mut slots.1.0, "keychain", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            file: shed_record::need(slots.0.0, "file")?,
            access_token: shed_record::need(slots.0.1, "access_token")?,
            refresh_token: shed_record::need(slots.0.2, "refresh_token")?,
            expires_at: shed_record::need(slots.0.3, "expires_at")?,
            account_id: shed_record::need(slots.0.4, "account_id")?,
            account_id_header: shed_record::need(slots.0.5, "account_id_header")?,
            token_uri_pointer: shed_record::need(slots.0.6, "token_uri_pointer")?,
            refresh_url: shed_record::need(slots.0.7, "refresh_url")?,
            client_id_pointer: shed_record::need(slots.0.8, "client_id_pointer")?,
            client_id: shed_record::need(slots.0.9, "client_id")?,
            client_secret_pointer: shed_record::need(slots.0.10, "client_secret_pointer")?,
            refresh_format: slots.0.11.unwrap_or_default(),
            keychain: slots.1.0.unwrap_or_default(),
        })
    }

    fn count(&self) -> usize {
        4
            + usize::from(self.expires_at.is_some())
            + usize::from(self.account_id.is_some())
            + usize::from(self.account_id_header.is_some())
            + usize::from(self.token_uri_pointer.is_some())
            + usize::from(self.refresh_url.is_some())
            + usize::from(self.client_id_pointer.is_some())
            + usize::from(self.client_id.is_some())
            + usize::from(self.client_secret_pointer.is_some())
            + usize::from(!std::ops::Not::not(&self.keychain))
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("file", &self.file)?;
        to.serialize_field("access_token", &self.access_token)?;
        to.serialize_field("refresh_token", &self.refresh_token)?;
        if self.expires_at.is_some() {
            to.serialize_field("expires_at", &self.expires_at)?;
        }
        if self.account_id.is_some() {
            to.serialize_field("account_id", &self.account_id)?;
        }
        if self.account_id_header.is_some() {
            to.serialize_field("account_id_header", &self.account_id_header)?;
        }
        if self.token_uri_pointer.is_some() {
            to.serialize_field("token_uri_pointer", &self.token_uri_pointer)?;
        }
        if self.refresh_url.is_some() {
            to.serialize_field("refresh_url", &self.refresh_url)?;
        }
        if self.client_id_pointer.is_some() {
            to.serialize_field("client_id_pointer", &self.client_id_pointer)?;
        }
        if self.client_id.is_some() {
            to.serialize_field("client_id", &self.client_id)?;
        }
        if self.client_secret_pointer.is_some() {
            to.serialize_field("client_secret_pointer", &self.client_secret_pointer)?;
        }
        to.serialize_field("refresh_format", &self.refresh_format)?;
        if !std::ops::Not::not(&self.keychain) {
            to.serialize_field("keychain", &self.keychain)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ProxyOAuth: write, read);

impl shed_record::Unit for ProxyMode {
    const NAME: &'static str = "ProxyMode";
    const WIRE: &'static [&'static str] = &["passthrough", "cloud-code"];

    fn nth(at: usize) -> ::core::option::Option<Self> {
        match at {
            0 => ::core::option::Option::Some(Self::Passthrough),
            1 => ::core::option::Option::Some(Self::CloudCode),
            _ => ::core::option::Option::None,
        }
    }

    fn wire(&self) -> (u32, &'static str) {
        match self {
            Self::Passthrough => (0, "passthrough"),
            Self::CloudCode => (1, "cloud-code"),
        }
    }
}
shed_record::codec!(ProxyMode: write_unit, read_unit);

impl shed_record::Record for ProxyVm {
    const NAME: &'static str = "ProxyVm";
    const KEYS: &'static [&'static str] = &["cmd", "session_effort", "env", "files", "acp_auth_method", "acp_auth_meta"];
    const FIELDS: usize = 6;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<bool>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<Option<String>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "cmd", map),
            1 => shed_record::fill(&mut slots.0.1, "session_effort", map),
            2 => shed_record::fill(&mut slots.0.2, "env", map),
            3 => shed_record::fill(&mut slots.0.3, "files", map),
            4 => shed_record::fill(&mut slots.0.4, "acp_auth_method", map),
            5 => shed_record::fill(&mut slots.0.5, "acp_auth_meta", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            cmd: slots.0.0.unwrap_or_default(),
            session_effort: slots.0.1.unwrap_or_default(),
            env: slots.0.2.unwrap_or_default(),
            files: slots.0.3.unwrap_or_default(),
            acp_auth_method: shed_record::need(slots.0.4, "acp_auth_method")?,
            acp_auth_meta: shed_record::need(slots.0.5, "acp_auth_meta")?,
        })
    }

    fn count(&self) -> usize {
        usize::from(!Vec::is_empty(&self.cmd))
            + usize::from(!std::ops::Not::not(&self.session_effort))
            + usize::from(!BTreeMap::is_empty(&self.env))
            + usize::from(!BTreeMap::is_empty(&self.files))
            + usize::from(self.acp_auth_method.is_some())
            + usize::from(self.acp_auth_meta.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        if !Vec::is_empty(&self.cmd) {
            to.serialize_field("cmd", &self.cmd)?;
        }
        if !std::ops::Not::not(&self.session_effort) {
            to.serialize_field("session_effort", &self.session_effort)?;
        }
        if !BTreeMap::is_empty(&self.env) {
            to.serialize_field("env", &self.env)?;
        }
        if !BTreeMap::is_empty(&self.files) {
            to.serialize_field("files", &self.files)?;
        }
        if self.acp_auth_method.is_some() {
            to.serialize_field("acp_auth_method", &self.acp_auth_method)?;
        }
        if self.acp_auth_meta.is_some() {
            to.serialize_field("acp_auth_meta", &self.acp_auth_meta)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ProxyVm: write, read);

impl shed_record::Record for ProxyRecord {
    const NAME: &'static str = "ProxyRecord";
    const KEYS: &'static [&'static str] = &["upstream", "paths", "base_url_var", "key_var", "auth", "append", "strip", "synthetic_refresh_path", "mode", "oauth", "vm"];
    const FIELDS: usize = 11;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<BTreeMap<String, String>>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<Option<String>>,
            ::core::option::Option<ProxyMode>,
            ::core::option::Option<Option<ProxyOAuth>>,
            ::core::option::Option<Option<ProxyVm>>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "upstream", map),
            1 => shed_record::fill(&mut slots.0.1, "paths", map),
            2 => shed_record::fill(&mut slots.0.2, "base_url_var", map),
            3 => shed_record::fill(&mut slots.0.3, "key_var", map),
            4 => shed_record::fill(&mut slots.0.4, "auth", map),
            5 => shed_record::fill(&mut slots.0.5, "append", map),
            6 => shed_record::fill(&mut slots.0.6, "strip", map),
            7 => shed_record::fill(&mut slots.0.7, "synthetic_refresh_path", map),
            8 => shed_record::fill(&mut slots.0.8, "mode", map),
            9 => shed_record::fill(&mut slots.0.9, "oauth", map),
            10 => shed_record::fill(&mut slots.0.10, "vm", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            upstream: shed_record::need(slots.0.0, "upstream")?,
            paths: shed_record::need(slots.0.1, "paths")?,
            base_url_var: slots.0.2.unwrap_or_default(),
            key_var: slots.0.3.unwrap_or_default(),
            auth: shed_record::need(slots.0.4, "auth")?,
            append: slots.0.5.unwrap_or_default(),
            strip: slots.0.6.unwrap_or_default(),
            synthetic_refresh_path: shed_record::need(slots.0.7, "synthetic_refresh_path")?,
            mode: slots.0.8.unwrap_or_default(),
            oauth: shed_record::need(slots.0.9, "oauth")?,
            vm: shed_record::need(slots.0.10, "vm")?,
        })
    }

    fn count(&self) -> usize {
        7
            + usize::from(!Vec::is_empty(&self.strip))
            + usize::from(self.synthetic_refresh_path.is_some())
            + usize::from(self.oauth.is_some())
            + usize::from(self.vm.is_some())
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("upstream", &self.upstream)?;
        to.serialize_field("paths", &self.paths)?;
        to.serialize_field("base_url_var", &self.base_url_var)?;
        to.serialize_field("key_var", &self.key_var)?;
        to.serialize_field("auth", &self.auth)?;
        to.serialize_field("append", &self.append)?;
        if !Vec::is_empty(&self.strip) {
            to.serialize_field("strip", &self.strip)?;
        }
        if self.synthetic_refresh_path.is_some() {
            to.serialize_field("synthetic_refresh_path", &self.synthetic_refresh_path)?;
        }
        to.serialize_field("mode", &self.mode)?;
        if self.oauth.is_some() {
            to.serialize_field("oauth", &self.oauth)?;
        }
        if self.vm.is_some() {
            to.serialize_field("vm", &self.vm)?;
        }
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(ProxyRecord: write, read);

impl shed_record::Record for CredentialsRecord {
    const NAME: &'static str = "CredentialsRecord";
    const KEYS: &'static [&'static str] = &["file", "default_dir", "service", "folder_hash", "keychain", "missing"];
    const FIELDS: usize = 6;
    const DENY: bool = true;
    type Slots = (
        (
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<String>,
            ::core::option::Option<usize>,
            ::core::option::Option<Vec<String>>,
            ::core::option::Option<i32>,
        ),
    );

    fn take<'de, A: serde::de::MapAccess<'de>>(
        slots: &mut Self::Slots,
        key: usize,
        map: &mut A,
    ) -> ::core::result::Result<(), A::Error> {
        match key {
            0 => shed_record::fill(&mut slots.0.0, "file", map),
            1 => shed_record::fill(&mut slots.0.1, "default_dir", map),
            2 => shed_record::fill(&mut slots.0.2, "service", map),
            3 => shed_record::fill(&mut slots.0.3, "folder_hash", map),
            4 => shed_record::fill(&mut slots.0.4, "keychain", map),
            5 => shed_record::fill(&mut slots.0.5, "missing", map),
            _ => ::core::result::Result::Ok(()),
        }
    }

    fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {
        ::core::result::Result::Ok(Self {
            file: shed_record::need(slots.0.0, "file")?,
            default_dir: shed_record::need(slots.0.1, "default_dir")?,
            service: shed_record::need(slots.0.2, "service")?,
            folder_hash: shed_record::need(slots.0.3, "folder_hash")?,
            keychain: shed_record::need(slots.0.4, "keychain")?,
            missing: shed_record::need(slots.0.5, "missing")?,
        })
    }

    fn count(&self) -> usize {
        6
    }

    fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {
        to.serialize_field("file", &self.file)?;
        to.serialize_field("default_dir", &self.default_dir)?;
        to.serialize_field("service", &self.service)?;
        to.serialize_field("folder_hash", &self.folder_hash)?;
        to.serialize_field("keychain", &self.keychain)?;
        to.serialize_field("missing", &self.missing)?;
        ::core::result::Result::Ok(())
    }
}
shed_record::codec!(CredentialsRecord: write, read);
