#![forbid(unsafe_code)]

use std::iter::Peekable;

use proc_macro::{Delimiter, TokenStream, TokenTree, token_stream::IntoIter};

type Tokens = Peekable<IntoIter>;

/// Writes `Serialize` and `Deserialize` over `shed_record`'s shared codec.
#[proc_macro_derive(Record, attributes(serde))]
pub fn record(input: TokenStream) -> TokenStream {
    let code = item(input).unwrap_or_else(|why| {
        format!(
            "::core::compile_error!({:?});",
            format!("Record: {why}; use serde's Serialize and Deserialize")
        )
    });
    code.parse().unwrap_or_default()
}

#[derive(Default)]
struct Attrs(Vec<(String, Option<String>)>);

impl Attrs {
    fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    fn get(&self, key: &str) -> Option<&str> {
        let (_, value) = self.0.iter().find(|(k, _)| k == key)?;
        value.as_deref()
    }

    fn only(&self, keys: &[&str]) -> Result<(), String> {
        match self.0.iter().find(|(k, _)| !keys.contains(&k.as_str())) {
            Some((key, _)) => Err(format!("`#[serde({key})]` is not a plain record's")),
            None => Ok(()),
        }
    }
}

struct Member {
    name: String,
    ty: String,
    attrs: Attrs,
}

fn item(input: TokenStream) -> Result<String, String> {
    let mut tokens = input.into_iter().peekable();
    let attrs = attributes(&mut tokens)?;
    visibility(&mut tokens);
    let kind = word(&mut tokens)?;
    let name = word(&mut tokens)?;
    let Some(TokenTree::Group(body)) = tokens.next() else {
        return Err(format!("{name} is generic or has no body"));
    };
    if body.delimiter() != Delimiter::Brace {
        return Err(format!("{name} is no struct with named fields"));
    }
    let members = members(body.stream(), kind == "struct")?;
    if kind == "struct" {
        attrs.only(&["default", "deny_unknown_fields"])?;
        structure(&name, &attrs, &members)
    } else {
        attrs.only(&["rename_all"])?;
        units(&name, &attrs, &members)
    }
}

fn members(body: TokenStream, typed: bool) -> Result<Vec<Member>, String> {
    let mut tokens = body.into_iter().peekable();
    let mut found = Vec::new();
    while tokens.peek().is_some() {
        let attrs = attributes(&mut tokens)?;
        visibility(&mut tokens);
        let name = word(&mut tokens)?;
        let rest = until_comma(&mut tokens);
        let ty = match (typed, rest.strip_prefix(':')) {
            (true, Some(ty)) => ty.to_owned(),
            (false, None) if rest.is_empty() => rest,
            _ => return Err(format!("`{name}` is no unit variant")),
        };
        found.push(Member { name, ty, attrs });
    }
    Ok(found)
}

fn attributes(tokens: &mut Tokens) -> Result<Attrs, String> {
    let mut attrs = Attrs::default();
    while matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '#') {
        tokens.next();
        let Some(TokenTree::Group(attr)) = tokens.next() else {
            return Err("a `#` with no attribute".to_owned());
        };
        let mut inner = attr.stream().into_iter();
        if let (Some(TokenTree::Ident(name)), Some(TokenTree::Group(args))) =
            (inner.next(), inner.next())
            && name.to_string() == "serde"
        {
            let mut args = args.stream().into_iter().peekable();
            while args.peek().is_some() {
                let key = word(&mut args)?;
                let value = until_comma(&mut args);
                let value = value
                    .strip_prefix('=')
                    .map(|v| v.trim().trim_matches('"').to_owned());
                attrs.0.push((key, value));
            }
        }
    }
    Ok(attrs)
}

fn visibility(tokens: &mut Tokens) {
    if matches!(tokens.peek(), Some(TokenTree::Ident(i)) if i.to_string() == "pub") {
        tokens.next();
        tokens.next_if(|t| matches!(t, TokenTree::Group(_)));
    }
}

fn word(tokens: &mut Tokens) -> Result<String, String> {
    match tokens.next() {
        Some(TokenTree::Ident(name)) => Ok(name.to_string()),
        other => Err(format!("expected a name, found {other:?}")),
    }
}

fn until_comma(tokens: &mut Tokens) -> String {
    let mut depth = 0_usize;
    let mut taken = Vec::new();
    for token in tokens.by_ref() {
        if let TokenTree::Punct(p) = &token {
            match p.as_char() {
                ',' if depth == 0 => break,
                '<' => depth += 1,
                '>' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        taken.push(token);
    }
    taken.into_iter().collect::<TokenStream>().to_string()
}

fn structure(name: &str, attrs: &Attrs, fields: &[Member]) -> Result<String, String> {
    let whole = attrs.has("default");
    let (mut keys, mut aliases) = (Vec::new(), Vec::new());
    let (mut types, mut takes, mut builds, mut puts) =
        (String::new(), String::new(), String::new(), String::new());
    let (mut always, mut maybe) = (0_usize, String::new());
    for (at, field) in fields.iter().enumerate() {
        let Member {
            name: ident,
            ty,
            attrs,
        } = field;
        attrs.only(&["default", "skip_serializing_if", "rename", "alias"])?;
        let key = attrs
            .get("rename")
            .unwrap_or(ident.trim_start_matches("r#"));
        let slot = format!("slots.{}.{}", at / 12, at % 12);
        types += match at % 12 {
            0 if at > 0 => "), (",
            _ => "",
        };
        types.extend([format!("::core::option::Option<{ty}>, ")]);
        let mut arm = at.to_string();
        if let Some(alias) = attrs.get("alias") {
            arm.extend([format!(" | {}", fields.len() + aliases.len())]);
            aliases.push(alias.to_owned());
        }
        takes.extend([format!(
            "{arm} => ::shed_record::fill(&mut {slot}, {key:?}, map),\n"
        )]);
        builds.extend([match attrs.get("default") {
            Some(path) => format!("{ident}: {slot}.unwrap_or_else({path}),\n"),
            None if attrs.has("default") => format!("{ident}: {slot}.unwrap_or_default(),\n"),
            None if whole => format!("{ident}: {slot}.unwrap_or(whole.{ident}),\n"),
            None => format!("{ident}: ::shed_record::need({slot}, {key:?})?,\n"),
        }]);
        let put = format!("to.serialize_field({key:?}, &self.{ident})?;\n");
        puts.extend([if let Some(skip) = attrs.get("skip_serializing_if") {
            maybe.extend([format!(" + usize::from(!{skip}(&self.{ident}))")]);
            format!("if !{skip}(&self.{ident}) {{ {put} }}\n")
        } else {
            always += 1;
            put
        }]);
        keys.push(key.to_owned());
    }
    keys.extend(aliases);
    let whole = if whole {
        "let whole = Self::default();"
    } else {
        ""
    };
    Ok(format!(
        "#[automatically_derived]
impl ::shed_record::Record for {name} {{
    const NAME: &'static str = {name:?};
    const KEYS: &'static [&'static str] = &{keys:?};
    const FIELDS: usize = {len};
    const DENY: bool = {deny};
    type Slots = (({types}),);
    fn take<'de, A: ::serde::de::MapAccess<'de>>(slots: &mut Self::Slots, key: usize, map: &mut A) -> ::core::result::Result<(), A::Error> {{
        match key {{
{takes}            _ => ::core::result::Result::Ok(()),
        }}
    }}
    fn build<E: ::serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {{
        {whole}
        ::core::result::Result::Ok(Self {{ {builds} }})
    }}
    fn count(&self) -> usize {{ {always}{maybe} }}
    fn put<S: ::serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {{
        {puts}
        ::core::result::Result::Ok(())
    }}
}}
{impls}",
        len = fields.len(),
        deny = attrs.has("deny_unknown_fields"),
        impls = impls(name, ""),
    ))
}

fn units(name: &str, attrs: &Attrs, variants: &[Member]) -> Result<String, String> {
    let (mut keys, mut nth, mut wire) = (Vec::new(), String::new(), String::new());
    for (at, variant) in variants.iter().enumerate() {
        variant.attrs.only(&["rename"])?;
        let ident = &variant.name;
        let key = match (variant.attrs.get("rename"), attrs.get("rename_all")) {
            (Some(key), _) => key.to_owned(),
            (None, None) => ident.clone(),
            (None, Some("lowercase")) => ident.to_ascii_lowercase(),
            (None, Some("snake_case")) => split(ident, '_'),
            (None, Some("kebab-case")) => split(ident, '-'),
            (None, Some(case)) => return Err(format!("no case {case:?}")),
        };
        nth.extend([format!(
            "{at} => ::core::option::Option::Some(Self::{ident}),\n"
        )]);
        wire.extend([format!("Self::{ident} => ({at}, {key:?}),\n")]);
        keys.push(key);
    }
    Ok(format!(
        "#[automatically_derived]
impl ::shed_record::Unit for {name} {{
    const NAME: &'static str = {name:?};
    const WIRE: &'static [&'static str] = &{keys:?};
    fn nth(at: usize) -> ::core::option::Option<Self> {{
        match at {{
{nth}            _ => ::core::option::Option::None,
        }}
    }}
    fn wire(&self) -> (u32, &'static str) {{
        match self {{
{wire}        }}
    }}
}}
{impls}",
        impls = impls(name, "_unit"),
    ))
}

fn impls(name: &str, kind: &str) -> String {
    format!(
        "#[automatically_derived]
impl ::serde::Serialize for {name} {{
    fn serialize<S: ::serde::Serializer>(&self, to: S) -> ::core::result::Result<S::Ok, S::Error> {{
        ::shed_record::write{kind}(self, to)
    }}
}}
#[automatically_derived]
impl<'de> ::serde::Deserialize<'de> for {name} {{
    fn deserialize<D: ::serde::Deserializer<'de>>(from: D) -> ::core::result::Result<Self, D::Error> {{
        ::shed_record::read{kind}(from)
    }}
}}
"
    )
}

fn split(ident: &str, by: char) -> String {
    let mut out = String::new();
    for c in ident.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(by);
        }
        out.extend(c.to_lowercase());
    }
    out
}
