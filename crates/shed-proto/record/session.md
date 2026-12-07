type: Option<crate::Session>
serde: skip_serializing_if = "Option::is_none"

how a session is set up: where the brief goes (`brief`), the constants that hide the personal setup (`hide`), the tool list (`tools`) and each built-in's switch (`builtins`), what makes it ask (`ask`) and where an app's settings go (`settings`); each absence is a gap `Provider::session` reports; see [Session setup](session-setup.md)
