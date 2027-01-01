use std::iter;
use std::ops::Range;

use crate::source::{Part, Source};

#[derive(Default)]
struct Attrs {
    serde: Vec<(String, Option<String>)>,
    unread: Option<String>,
    null: bool,
    record: bool,
    serialize: Vec<Vec<String>>,
    skips: Vec<Vec<String>>,
}

impl Attrs {
    fn has(&self, key: &str) -> bool {
        self.serde.iter().any(|(k, _)| k == key)
    }

    fn get(&self, key: &str) -> Option<&str> {
        let (_, value) = self.serde.iter().find(|(k, _)| k == key)?;
        value.as_deref()
    }

    fn aliases(&self) -> impl Iterator<Item = &str> {
        let named = self.serde.iter().filter(|(k, _)| k == "alias");
        named.filter_map(|(_, value)| value.as_deref())
    }

    fn skips_when(&self, derived: &[String]) -> bool {
        let holds = |tests: &Vec<String>| tests.iter().all(|test| derived.contains(test));
        self.skips.iter().any(holds)
    }

    fn only(&self, keys: &[&str]) -> Result<(), String> {
        let other = |k: &&(String, Option<String>)| !keys.contains(&k.0.as_str());
        match self.serde.iter().find(other) {
            Some((key, _)) => Err(format!("`serde({key})` is not a plain record's")),
            None => self.unread.as_ref().map_or(Ok(()), |arg| {
                Err(format!("`serde({arg})` is no string without escapes"))
            }),
        }
    }

    fn read(&mut self, attr: Part, tests: &[String]) {
        if let Some(args) = attr.inside("cfg_attr") {
            let args = args.split();
            let Some((test, args)) = args.split_first() else {
                return;
            };
            let within = [tests, &[test.words()]].concat();
            for arg in args {
                if test.bare == "false" {
                    self.null |= arg.bare == "null";
                    self.record |= arg.bare == "record";
                } else {
                    self.read(*arg, &within);
                }
            }
        } else if let Some(args) = attr.inside("derive") {
            let named = |t: &Part| t.bare.rsplit("::").next().map(str::trim) == Some("Serialize");
            if args.split().iter().any(named) {
                self.serialize.push(tests.to_vec());
            }
        } else if let Some(args) = attr.inside("serde") {
            for arg in args.split() {
                self.read_serde(arg, tests);
            }
        }
    }

    fn read_serde(&mut self, arg: Part, tests: &[String]) {
        let (key, value) = arg.split_at(arg.find(&['=']).unwrap_or(arg.bare.len()));
        let value = value.after("=").map(|value| {
            let text = value.plain.strip_prefix('"');
            let text = text.and_then(|text| text.strip_suffix('"'));
            if text.is_none_or(|text| text.contains('\\')) {
                self.unread = Some(arg.words());
            }
            text.unwrap_or(value.plain).to_owned()
        });
        let key = key.bare.trim().to_owned();
        if key == "skip_serializing_if" {
            self.skips.push(tests.to_vec());
        }
        self.serde.push((key, value));
    }
}

struct Item<'a> {
    attrs: Attrs,
    kind: &'a str,
    name: &'a str,
    rest: Part<'a>,
}

struct Member<'a> {
    at: usize,
    name: &'a str,
    ty: String,
    attrs: Attrs,
}

/// The tables of every marked item in `text`, in its order.
pub fn tables(text: &str) -> Result<String, String> {
    let source = Source::new(text);
    let items = items(source.whole())?;
    let marked = items.iter().filter(|item| item.attrs.record);
    marked.map(table).collect()
}

fn items(whole: Part) -> Result<Vec<Item>, String> {
    let (mut found, mut rest) = (Vec::new(), whole);
    while let Some(at) = rest.bare.find("#[") {
        let (attrs, after) = attributes(rest.split_at(at).1)?;
        rest = after;
        let (kind, after) = visible(after).word();
        let (name, after) = after.word();
        if ["struct", "enum"].contains(&kind) {
            found.push(Item {
                attrs,
                kind,
                name,
                rest: after,
            });
        } else if attrs.record {
            return Err(format!(
                "`{kind} {name}` is marked `record`: no struct or enum"
            ));
        }
    }
    Ok(found)
}

fn table(item: &Item) -> Result<String, String> {
    let Item {
        attrs, kind, name, ..
    } = item;
    let refuse = |why: &str| format!("{name}: {why}; derive serde's Serialize and Deserialize");
    if !item.rest.bare.starts_with('{') {
        return Err(refuse("generic, or no named fields"));
    }
    let written = item.rest.body().and_then(|body| {
        let body = body.ok_or("no body")?;
        if *kind == "struct" {
            structure(name, attrs, &members(body, field)?)
        } else {
            units(name, attrs, &members(body, unit)?)
        }
    });
    written.map_err(|why| refuse(&why))
}

fn attributes(part: Part) -> Result<(Attrs, Part), String> {
    let (mut attrs, mut rest) = (Attrs::default(), part.trim());
    while let Some(from) = rest.after("#[") {
        let end = from.find(&[']']);
        let end = end.ok_or_else(|| format!("no end of the attribute `{}`", from.plain))?;
        let (attr, after) = from.split_at(end);
        attrs.read(attr.trim(), &[]);
        rest = after.split_at(1).1.trim();
    }
    Ok((attrs, rest))
}

fn visible(part: Part) -> Part {
    let ("pub", rest) = part.word() else {
        return part;
    };
    let within = rest.after("(").and_then(|within| {
        let end = within.find(&[')'])?;
        within.split_at(end).1.after(")")
    });
    within.unwrap_or(rest)
}

fn members<'a>(
    body: Part<'a>,
    one: fn(Part<'a>) -> Result<Member<'a>, String>,
) -> Result<Vec<Member<'a>>, String> {
    body.split().into_iter().map(one).collect()
}

fn field(part: Part) -> Result<Member, String> {
    let (attrs, rest) = attributes(part)?;
    let named = visible(rest);
    let colon = named.find(&[':']);
    let colon = colon.ok_or_else(|| format!("`{}` is no named field", named.plain))?;
    let (name, ty) = named.split_at(colon);
    Ok(Member {
        at: rest.at,
        name: name.bare.trim(),
        ty: ty.split_at(1).1.words(),
        attrs,
    })
}

fn unit(part: Part) -> Result<Member, String> {
    let (attrs, rest) = attributes(part)?;
    let (name, after) = rest.word();
    if !after.bare.is_empty() {
        return Err(format!("`{}` is no unit variant", rest.plain));
    }
    Ok(Member {
        at: rest.at,
        name,
        ty: String::new(),
        attrs,
    })
}

/// Whether this type is an `Option`, by any of its paths.
#[must_use]
pub fn is_option(ty: &str) -> bool {
    let path = ty.split('<').next().unwrap_or_default();
    let path: String = path.split_whitespace().collect();
    let path = path.trim_matches(':');
    ["Option", "std::option::Option", "core::option::Option"].contains(&path)
}

fn unsaid(whole: Part) -> Result<Vec<Member>, String> {
    let mut found = Vec::new();
    for item in &items(whole)? {
        let derived = &item.attrs.serialize;
        if derived.is_empty() {
            continue;
        }
        let fields = all_fields(item).map_err(|why| format!("{}: {why}", item.name))?;
        found.extend(fields.into_iter().filter(|field| {
            let skipped = derived.iter().all(|tests| field.attrs.skips_when(tests));
            is_option(&field.ty) && !field.attrs.null && !skipped
        }));
    }
    Ok(found)
}

fn all_fields<'a>(item: &Item<'a>) -> Result<Vec<Member<'a>>, String> {
    let Some(body) = item.rest.body()? else {
        return Ok(Vec::new());
    };
    if item.kind == "struct" {
        return members(body, field);
    }
    let mut found = Vec::new();
    for variant in body.split() {
        if let Some(body) = attributes(variant)?.1.body()? {
            found.extend(members(body, field)?);
        }
    }
    Ok(found)
}

/// Refuses an `Option` field of an item with serde's own `Serialize` that says neither `null` nor, in every build that derives it, `skip_serializing_if`, as its `None` would be sent as `null`.
pub fn nulls_are_said(text: &str) -> Result<(), String> {
    let source = Source::new(text);
    match unsaid(source.whole())?.first() {
        Some(Member { name, ty, .. }) => Err(format!(
            "`{name}: {ty}`: say `skip_serializing_if` in every build that derives `Serialize`, or `#[cfg_attr(false, null)]`"
        )),
        None => Ok(()),
    }
}

/// `text` with `skip_serializing_if` on each field `nulls_are_said` would refuse; a field that says it in some builds only is refused.
pub fn left_out(text: &str) -> Result<String, String> {
    let source = Source::new(text);
    let (mut out, mut done) = (String::new(), 0);
    for field in unsaid(source.whole())? {
        if field.attrs.has("skip_serializing_if") {
            let (name, ty) = (field.name, field.ty);
            return Err(format!(
                "`{name}: {ty}` says `skip_serializing_if` in some builds only"
            ));
        }
        let (before, _) = text.split_at(field.at);
        out.push_str(before.split_at(done).1);
        out.push_str("#[serde(skip_serializing_if = \"::core::option::Option::is_none\")]");
        let (_, indent) = before.rsplit_once('\n').unwrap_or(("", before));
        if indent.trim().is_empty() {
            out.extend(["\n", indent]);
        } else {
            out.push(' ');
        }
        done = field.at;
    }
    out.push_str(text.split_at(done).1);
    Ok(out)
}

fn structure(name: &str, attrs: &Attrs, fields: &[Member]) -> Result<String, String> {
    attrs.only(&["default", "deny_unknown_fields"])?;
    let whole = attrs.has("default");
    let (mut keys, mut aliases) = (Vec::new(), Vec::new());
    let (mut types, mut takes, mut builds, mut puts) = (Vec::new(), vec![], vec![], vec![]);
    let (mut always, mut counts) = (0_usize, Vec::new());
    for (at, field) in fields.iter().enumerate() {
        let Member {
            name: ident,
            ty,
            attrs,
            ..
        } = field;
        attrs.only(&["default", "skip_serializing_if", "rename", "alias"])?;
        let key = attrs
            .get("rename")
            .unwrap_or(ident.trim_start_matches("r#"));
        let slot = format!("slots.{}.{}", at / 12, at % 12);
        types.push(format!("::core::option::Option<{ty}>,"));
        let first = fields.len() + aliases.len();
        aliases.extend(attrs.aliases().map(str::to_owned));
        let arm = arm(at, first..fields.len() + aliases.len());
        takes.push(format!(
            "{arm} => shed_record::fill(&mut {slot}, {key:?}, map),\n"
        ));
        builds.push(match attrs.get("default") {
            Some(path) => format!("{ident}: {slot}.unwrap_or_else({path}),\n"),
            None if attrs.has("default") => format!("{ident}: {slot}.unwrap_or_default(),\n"),
            None if whole => format!("{ident}: {slot}.unwrap_or(whole.{ident}),\n"),
            None => format!("{ident}: shed_record::need({slot}, {key:?})?,\n"),
        });
        let put = format!("to.serialize_field({key:?}, &self.{ident})?;\n");
        let field = format!("self.{ident}");
        let sent = match attrs.get("skip_serializing_if") {
            None | Some("Option::is_none") if is_option(ty) && !attrs.null => {
                Some(format!("{field}.is_some()"))
            }
            skip => skip.map(|skip| format!("!{skip}(&{field})")),
        };
        puts.push(if let Some(sent) = sent {
            counts.push(format!("usize::from({sent})"));
            format!("if {sent} {{\n{put}}}\n")
        } else {
            always += 1;
            put
        });
        keys.push(key.to_owned());
    }
    keys.extend(aliases);
    if always > 0 || counts.is_empty() {
        counts.insert(0, always.to_string());
    }
    let slots: Vec<String> = types
        .chunks(12)
        .map(|group| format!("(\n{}\n),\n", group.join("\n")))
        .collect();
    Ok(format!(
        "
impl shed_record::Record for {name} {{
const NAME: &'static str = {name:?};
const KEYS: &'static [&'static str] = &{keys:?};
const FIELDS: usize = {len};
const DENY: bool = {deny};
type Slots = (
{slots});

fn take<'de, A: serde::de::MapAccess<'de>>(
slots: &mut Self::Slots,
key: usize,
map: &mut A,
) -> ::core::result::Result<(), A::Error> {{
match key {{
{takes}_ => ::core::result::Result::Ok(()),
}}
}}

fn build<E: serde::de::Error>(slots: Self::Slots) -> ::core::result::Result<Self, E> {{
{whole}::core::result::Result::Ok(Self {{
{builds}}})
}}

fn count(&self) -> usize {{
{counts}
}}

fn put<S: serde::ser::SerializeStruct>(&self, to: &mut S) -> ::core::result::Result<(), S::Error> {{
{puts}::core::result::Result::Ok(())
}}
}}
shed_record::codec!({name}: write, read);
",
        len = fields.len(),
        deny = attrs.has("deny_unknown_fields"),
        slots = slots.concat(),
        takes = takes.concat(),
        whole = if whole {
            "let whole = Self::default();\n"
        } else {
            ""
        },
        builds = builds.concat(),
        counts = counts.join("\n+ "),
        puts = puts.concat(),
    ))
}

fn arm(at: usize, aliases: Range<usize>) -> String {
    if aliases.len() > 1 && aliases.start == at + 1 {
        return format!("{at}..{}", aliases.end);
    }
    let keys = iter::once(at).chain(aliases).map(|key| key.to_string());
    keys.collect::<Vec<_>>().join(" | ")
}

fn units(name: &str, attrs: &Attrs, variants: &[Member]) -> Result<String, String> {
    attrs.only(&["rename_all"])?;
    let (mut keys, mut nth, mut wire) = (Vec::new(), Vec::new(), Vec::new());
    for (at, variant) in variants.iter().enumerate() {
        variant.attrs.only(&["rename"])?;
        let ident = variant.name;
        let key = match (variant.attrs.get("rename"), attrs.get("rename_all")) {
            (Some(key), _) => key.to_owned(),
            (None, None) => ident.to_owned(),
            (None, Some("lowercase")) => ident.to_ascii_lowercase(),
            (None, Some("snake_case")) => cased(ident, '_'),
            (None, Some("kebab-case")) => cased(ident, '-'),
            (None, Some(case)) => return Err(format!("no case {case:?}")),
        };
        nth.push(format!(
            "{at} => ::core::option::Option::Some(Self::{ident}),\n"
        ));
        wire.push(format!("Self::{ident} => ({at}, {key:?}),\n"));
        keys.push(key);
    }
    Ok(format!(
        "
impl shed_record::Unit for {name} {{
const NAME: &'static str = {name:?};
const WIRE: &'static [&'static str] = &{keys:?};

fn nth(at: usize) -> ::core::option::Option<Self> {{
match at {{
{nth}_ => ::core::option::Option::None,
}}
}}

fn wire(&self) -> (u32, &'static str) {{
match self {{
{wire}}}
}}
}}
shed_record::codec!({name}: write_unit, read_unit);
",
        nth = nth.concat(),
        wire = wire.concat(),
    ))
}

fn cased(ident: &str, by: char) -> String {
    let mut out = String::new();
    for c in ident.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(by);
        }
        out.extend(c.to_lowercase());
    }
    out
}
