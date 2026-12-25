use regex_syntax::ast::{
    self, Ast, ClassAscii, ClassAsciiKind, ClassBracketed, ClassPerl, ClassPerlKind, ClassSet,
    ClassSetItem, Flag, FlagsItem, FlagsItemKind, GroupKind, RepetitionKind, RepetitionRange,
};
use regex_syntax::hir::{Hir, translate::TranslatorBuilder};

pub(crate) const COUNT_MAX: u32 = 1000;
pub(crate) const DEPTH_MAX: usize = 100;
pub(crate) const STEPS_MAX: usize = 4000;
pub(crate) const NEST_MAX: u32 = 250;
pub(crate) const SIZE_MAX: usize = 4 << 20;
pub(crate) const SOURCE_MAX: usize = 64 << 10;
const CHARS: usize = 0x11_0000;
const FOLD_MAX: usize = 64 * CHARS;

pub(crate) fn read(re: &str, word: bool, ignore_case: bool) -> Result<(String, Hir), String> {
    let mut parser = ast::parse::ParserBuilder::new()
        .nest_limit(NEST_MAX)
        .build();
    let mut tree = parser.parse(re).map_err(|e| e.kind().to_string())?;
    let edges = if word { 2 } else { 0 };
    let mut folded = 0;
    if limit(&mut tree, 0, &mut folded)?.saturating_add(edges) >= STEPS_MAX {
        return Err(format!(
            "over {STEPS_MAX} steps once its counts are expanded"
        ));
    }
    if folded > FOLD_MAX {
        return Err("too many wide character classes".into());
    }
    let source = if word {
        format!(r"(?-u:\b)(?:{tree})(?-u:\b)")
    } else {
        tree.to_string()
    };
    let hir = TranslatorBuilder::new()
        .case_insensitive(ignore_case)
        .build()
        .translate(re, &tree)
        .map_err(|e| e.kind().to_string())?;
    Ok((source, hir))
}

fn limit(tree: &mut Ast, depth: usize, folded: &mut usize) -> Result<usize, String> {
    let mut all = |trees: &mut [Ast]| {
        trees.iter_mut().try_fold(0usize, |n, t| {
            Ok::<_, String>(n.saturating_add(limit(t, depth, folded)?))
        })
    };
    match tree {
        Ast::Empty(_) | Ast::Flags(_) => Ok(0),
        Ast::Literal(_) | Ast::Dot(_) => Ok(1),
        Ast::ClassUnicode(_) => {
            *folded = folded.saturating_add(CHARS);
            Ok(1)
        }
        Ast::Assertion(edge) => {
            let span = edge.span;
            let items = [FlagsItemKind::Negation, FlagsItemKind::Flag(Flag::Unicode)];
            let items = items.map(|kind| FlagsItem { span, kind }).into();
            *tree = Ast::group(ast::Group {
                span,
                kind: GroupKind::NonCapturing(ast::Flags { span, items }),
                ast: Box::new(Ast::Assertion(edge.clone())),
            });
            Ok(1)
        }
        Ast::ClassPerl(class) => {
            *tree = Ast::class_bracketed(ascii(class));
            Ok(1)
        }
        Ast::ClassBracketed(class) => {
            *folded = folded.saturating_add(bracket(class).folded);
            Ok(1)
        }
        Ast::Concat(seq) => all(&mut seq.asts),
        Ast::Alternation(arms) => {
            let jumps = arms.asts.len().saturating_sub(1).saturating_mul(2);
            Ok(all(&mut arms.asts)?.saturating_add(jumps))
        }
        Ast::Group(group) => {
            if depth == DEPTH_MAX {
                return Err(format!("groups nested over {DEPTH_MAX} deep"));
            }
            if !matches!(group.kind, GroupKind::NonCapturing(_)) {
                let (span, items) = (group.span, Vec::new());
                group.kind = GroupKind::NonCapturing(ast::Flags { span, items });
            }
            limit(&mut group.ast, depth + 1, folded)
        }
        Ast::Repetition(rep) => {
            let (min, max) = match rep.op.kind {
                RepetitionKind::ZeroOrOne => (0, Some(1)),
                RepetitionKind::ZeroOrMore => (0, None),
                RepetitionKind::OneOrMore => (1, None),
                RepetitionKind::Range(RepetitionRange::Exactly(n)) => (n, Some(n)),
                RepetitionKind::Range(RepetitionRange::AtLeast(n)) => (n, None),
                RepetitionKind::Range(RepetitionRange::Bounded(min, max)) => (min, Some(max)),
            };
            if min.max(max.unwrap_or(0)) > COUNT_MAX {
                return Err(format!("a count over {COUNT_MAX}"));
            }
            let steps = limit(&mut rep.ast, depth, folded)?;
            let times = |n: u32, each: usize| each.saturating_mul(usize::try_from(n).unwrap_or(0));
            let rest = max.map_or(steps.saturating_add(2), |max| {
                times(max.saturating_sub(min), steps.saturating_add(1))
            });
            Ok(times(min, steps).saturating_add(rest))
        }
    }
}

fn ascii(class: &ClassPerl) -> ClassBracketed {
    let kind = match class.kind {
        ClassPerlKind::Digit => ClassAsciiKind::Digit,
        ClassPerlKind::Space => ClassAsciiKind::Space,
        ClassPerlKind::Word => ClassAsciiKind::Word,
    };
    let (span, negated) = (class.span, false);
    ClassBracketed {
        span,
        negated: class.negated,
        kind: ClassSet::Item(ClassSetItem::Ascii(ClassAscii {
            span,
            kind,
            negated,
        })),
    }
}

struct Wide {
    chars: usize,
    folded: usize,
}

impl Wide {
    fn of(chars: usize) -> Self {
        let folded = 0;
        Self { chars, folded }
    }

    fn with(self, other: &Self) -> Self {
        Self {
            chars: self.chars.saturating_add(other.chars).min(CHARS),
            folded: self.folded.saturating_add(other.folded),
        }
    }

    fn fold(self, negated: bool) -> Self {
        Self {
            chars: if negated { CHARS } else { self.chars },
            folded: self.folded.saturating_add(self.chars),
        }
    }
}

fn bracket(class: &mut ClassBracketed) -> Wide {
    ascii_set(&mut class.kind).fold(class.negated)
}

fn ascii_set(set: &mut ClassSet) -> Wide {
    match set {
        ClassSet::Item(item) => ascii_item(item),
        ClassSet::BinaryOp(op) => {
            let lhs = ascii_set(&mut op.lhs).fold(false);
            lhs.with(&ascii_set(&mut op.rhs).fold(false))
        }
    }
}

fn ascii_item(item: &mut ClassSetItem) -> Wide {
    match item {
        ClassSetItem::Perl(class) => {
            let mut class = ascii(class);
            let wide = bracket(&mut class);
            *item = ClassSetItem::Bracketed(Box::new(class));
            wide
        }
        ClassSetItem::Bracketed(class) => bracket(class),
        ClassSetItem::Union(union) => {
            let items = union.items.iter_mut().map(ascii_item);
            items.fold(Wide::of(0), |all, item| all.with(&item))
        }
        ClassSetItem::Unicode(_) => Wide::of(CHARS).fold(false),
        ClassSetItem::Ascii(class) => Wide::of(128).fold(class.negated),
        ClassSetItem::Range(range) => {
            let (start, end) = (u32::from(range.start.c), u32::from(range.end.c));
            let chars = end.saturating_sub(start).saturating_add(1);
            Wide::of(usize::try_from(chars).unwrap_or(CHARS))
        }
        ClassSetItem::Literal(_) => Wide::of(1),
        ClassSetItem::Empty(_) => Wide::of(0),
    }
}
