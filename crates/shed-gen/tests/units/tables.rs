use shed_gen::tables::{left_out, nulls_are_said, tables};

fn table(item: &str) -> Result<String, String> {
    tables(&format!("#[cfg_attr(false, record)]\n{item}\n"))
}

#[test]
fn a_none_is_left_out_unless_its_field_is_marked_null() {
    let text = "pub struct Two {\n    /// One, or none.\n    pub one: Option<u8>,\n    \
                #[cfg_attr(false, null)]\n    pub two: Option<BTreeMap<String, u8>>,\n}";
    let table = table(text).unwrap();
    assert!(table.contains("if self.one.is_some() {"), "{table}");
    assert!(!table.contains("self.two.is_some()"), "{table}");
    assert!(
        table.contains("1\n+ usize::from(self.one.is_some())"),
        "{table}"
    );
    assert!(
        table.contains("Option<Option<BTreeMap<String, u8>>>,"),
        "{table}"
    );
}

#[test]
fn only_a_marked_item_gets_a_table() {
    assert_eq!(
        tables("pub struct Free {\n    pub one: u8,\n}\n").unwrap(),
        ""
    );
}

#[test]
fn an_item_no_table_can_hold_is_refused_by_name() {
    for (item, why) in [
        (
            "pub enum Held {\n    One(u8),\n}",
            "Held: `One(u8)` is no unit variant",
        ),
        (
            "pub struct Pair(\n    u8,\n);\n}",
            "Pair: generic, or no named fields",
        ),
        (
            "pub struct Flat {\n    #[cfg_attr(feature = \"schema\", serde(flatten))]\n    pub one: u8,\n}",
            "Flat: `serde(flatten)` is not a plain record's",
        ),
        (
            "pub type Alias = u8;",
            "`type Alias` is marked `record`: no struct or enum",
        ),
        (
            "pub struct Open {\n    pub one: u8,",
            "Open: a `{` has no end",
        ),
    ] {
        let said = table(item).unwrap_err();
        assert!(said.starts_with(why), "{said}");
    }
}

#[test]
fn an_option_is_known_by_any_of_its_paths() {
    for root in [
        "",
        "std::option::",
        "::std::option::",
        "core::option::",
        "::core::option::",
    ] {
        for turbofish in ["", "::"] {
            let ty = format!("{root}Option{turbofish}<Vec<u32>>");
            let table = table(&format!("pub struct One {{\n    one: {ty},\n}}")).unwrap();
            assert!(table.contains("if self.one.is_some() {"), "{ty}: {table}");
        }
    }
    let table = table("pub struct One {\n    one: Vec<Option<u32>>,\n}").unwrap();
    assert!(!table.contains("is_some"), "{table}");
}

#[test]
fn a_none_serde_would_send_as_null_is_refused_until_its_field_says_so() {
    let item = |attr: &str| {
        let field = format!("{attr}\n        /// Its code.\n        code: Option<i32>,");
        format!(
            "#[derive(Debug, Serialize, Deserialize)]\npub enum Held {{\n    One {{\n        {field}\n    }},\n}}\n"
        )
    };
    let why = nulls_are_said(&item("")).unwrap_err();
    assert!(why.starts_with("`code: Option<i32>`: say"), "{why}");
    for attr in [
        "#[serde(skip_serializing_if = \"Option::is_none\")]",
        "#[cfg_attr(false, null)]",
    ] {
        assert_eq!(nulls_are_said(&item(attr)), Ok(()));
    }
    let free = "#[derive(Debug)]\npub struct Free {\n    pub one: Option<u8>,\n}\n";
    assert_eq!(nulls_are_said(free), Ok(()));
}

const SKIP: &str = r#"#[serde(skip_serializing_if = "::core::option::Option::is_none")]"#;

#[test]
fn a_field_is_read_whole_wherever_its_lines_break() {
    let item = |derive: &str, body: &str| format!("{derive}\npub enum Held {{\n{body}\n}}\n");
    let derive = "#[derive(Debug, Serialize)]";
    let broken = "#[derive(\n    Debug,\n    serde::Serialize,\n)]";
    for (derive, body) in [
        (derive, "    One { n: u8, code: Option<i32> },"),
        (broken, "    One { n: u8, code: Option<i32> },"),
        (
            derive,
            "    One {\n        code:\n            Option<i32>,\n    },",
        ),
        (
            derive,
            "    One { n: Map<u8, fn(u8) -> u8>, code: Option<i32> },",
        ),
        (
            derive,
            "    One { quote: [u8; '\"' as usize], code: Option<i32> },",
        ),
        (
            derive,
            "    One { #[doc = r#\"a \"quote, }\"#] code: Option<i32> },",
        ),
        (
            derive,
            "    One { /* null, /* } */ { */ code: Option<i32> },",
        ),
        (
            derive,
            "    One { #[doc = \"#[cfg_attr(false, null)]\"] code: Option<i32> },",
        ),
        (derive, "    One(u8),\n    Two { code: Option<i32> },"),
    ] {
        let text = item(derive, body);
        let why = nulls_are_said(&text).unwrap_err();
        assert!(why.starts_with("`code: Option<i32>`: say"), "{text}: {why}");
        let said = left_out(&text).unwrap();
        assert_eq!(said.matches(SKIP).count(), 1, "{said}");
        assert_eq!(nulls_are_said(&said), Ok(()), "{said}");
        assert_eq!(left_out(&said).unwrap(), said);
    }
}

#[test]
fn a_mark_is_its_fields_own_whatever_stands_between() {
    for between in [
        "",
        "#[doc = \"Its code.\"]",
        "/// Its code.\n",
        "#[serde(default)]",
    ] {
        let marked = format!("#[cfg_attr(false, null)]\n{between}\ncode: Option<i32>");
        let text = format!("#[derive(Serialize)]\npub struct Held {{\n{marked},\n}}\n");
        assert_eq!(left_out(&text).unwrap(), text);
        let text = text.replace(",\n}", ", next: Option<u8>,\n}");
        let said = left_out(&text).unwrap();
        assert_eq!(said, text.replace("next", &format!("{SKIP} next")));
    }
}

#[test]
fn a_field_list_that_cannot_be_read_is_refused() {
    let text = "#[derive(Serialize)]\npub enum Held {\n    One = 1 << 3,\n    Two { code: Option<i32> },\n}\n";
    let why = nulls_are_said(text).unwrap_err();
    assert_eq!(why, "Held: a `{` has no end");
}

#[test]
fn a_none_must_be_left_out_in_every_build_that_derives_serialize() {
    let text = |derive: &str, field: &str| {
        format!("{derive}\npub struct Held {{\n    {field}\n    code: Option<i32>,\n}}\n")
    };
    let skip = "serde(skip_serializing_if = \"Option::is_none\")";
    let plain = "#[derive(Debug, Serialize)]";
    let only = |test: &str, what: &str| format!("#[cfg_attr({test}, {what})]");
    let (schema, script) = ("feature = \"schema\"", "feature = \"script\"");
    let derived = only(schema, "derive(serde:: Serialize)");
    let nested = only(script, &format!("cfg_attr({schema}, {skip})"));
    for (derive, field) in [
        (plain, only(schema, skip)),
        (plain, only("test", skip)),
        (plain, nested.clone()),
        (&derived, only(script, skip)),
        (&derived, nested.clone()),
        (&format!("{derived}\n{plain}"), only(schema, skip)),
    ] {
        let text = text(derive, &field);
        let why = nulls_are_said(&text).unwrap_err();
        assert!(why.starts_with("`code: Option<i32>`: say"), "{text}: {why}");
        let why = left_out(&text).unwrap_err();
        assert!(why.ends_with("in some builds only"), "{text}: {why}");
    }
    let both = only(script, &format!("cfg_attr({schema}, derive(Serialize))"));
    for (derive, field) in [
        (plain, format!("#[{skip}]")),
        (&derived, format!("#[{skip}]")),
        (&derived, only(schema, skip)),
        (&both, only(schema, skip)),
        (&both, nested),
    ] {
        let text = text(derive, &field);
        assert_eq!(nulls_are_said(&text), Ok(()), "{text}");
    }
}

#[test]
fn an_options_path_is_known_wherever_it_is_split() {
    for ty in [
        "std::option::\n        Option<u32>",
        "::core\n    ::option\n    ::Option<u32>",
        "std :: option :: Option :: <u32>",
        "std::option:: /* its path */ Option\n<u32>",
    ] {
        let item = format!("pub struct One {{\n    one: {ty},\n}}");
        let table = table(&item).unwrap();
        assert!(table.contains("if self.one.is_some() {"), "{ty}: {table}");
        let why = nulls_are_said(&format!("#[derive(Serialize)]\n{item}")).unwrap_err();
        assert!(why.starts_with("`one: "), "{why}");
    }
}

#[test]
fn a_literal_in_a_type_is_written_as_it_stands() {
    for ty in [
        "[u8; \"tag\".len()]",
        "[u8; \"two  spaces,\n   > and a line\".len()]",
        "[u8; r#\"a \"quote\" // }\"#.len()]",
        "[u8; b'}' as usize]",
        "[u8; '\\'' as usize]",
    ] {
        let table = table(&format!("pub struct One {{\n    one:\n  {ty},\n}}")).unwrap();
        assert!(table.contains(&format!("Option<{ty}>,")), "{ty}: {table}");
    }
}

#[test]
fn an_empty_name_is_a_name_and_one_that_cannot_be_read_is_refused() {
    let item = |attr: &str| {
        table(&format!(
            "pub struct One {{\n    #[serde({attr})]\n    one: u8,\n}}"
        ))
    };
    for (attr, keys) in [
        ("rename = \"\"", "[\"\"]"),
        ("alias = \"\"", "[\"one\", \"\"]"),
        ("alias = \"\", alias = \"old\"", "[\"one\", \"\", \"old\"]"),
        ("default", "[\"one\"]"),
    ] {
        let table = item(attr).unwrap();
        assert!(table.contains(&format!("= &{keys};")), "{attr}: {table}");
    }
    for attr in ["rename = r\"\"", "alias = \"a\\\"b\"", "rename = NAME"] {
        let why = item(attr).unwrap_err();
        let said = format!("One: `serde({attr})` is no string without escapes");
        assert!(why.starts_with(&said), "{why}");
    }
}
