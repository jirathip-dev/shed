/// Where a node starts: the line and the column, both from 1, the column in code points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pos {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1.
    pub column: u32,
}

/// A whole program: the body of an async function.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    /// Its statements, in order.
    pub body: Vec<Stmt>,
}

/// `const` or `let`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decl {
    Const,
    Let,
}

/// A binding target with its default: `x = 1`, `{ a } = {}`.
pub type Binding = (Pattern, Option<Expr>);

/// What a `const`, `let`, parameter or `catch` binds.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Name(Pos, String),
    Object(Vec<(Key, Binding)>, Option<Box<Pattern>>),
    Array(Vec<Option<Binding>>, Option<Box<Pattern>>),
}

impl Pattern {
    pub(crate) fn parts(&self) -> (Vec<&Binding>, Option<&Self>) {
        match self {
            Self::Name(..) => (Vec::new(), None),
            Self::Object(props, rest) => (props.iter().map(|p| &p.1).collect(), rest.as_deref()),
            Self::Array(items, rest) => (items.iter().flatten().collect(), rest.as_deref()),
        }
    }

    pub(crate) fn names(&self, see: &mut impl FnMut(Pos, &str)) {
        if let Self::Name(pos, name) = self {
            return see(*pos, name);
        }
        let (parts, rest) = self.parts();
        let parts = parts.into_iter().map(|(p, _)| p);
        parts.chain(rest).for_each(|p| p.names(see));
    }
}

/// A property's key in an object literal or pattern.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Name(String),
    Computed(Box<Expr>),
}

/// A function, arrow or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// Where it starts.
    pub pos: Pos,
    /// Its name, when it has one.
    pub name: Option<String>,
    /// `async`.
    pub is_async: bool,
    /// An arrow function.
    pub arrow: bool,
    /// Its parameters with their defaults.
    pub params: Vec<Binding>,
    /// Its `...rest` parameter.
    pub rest: Option<Pattern>,
    /// Its body; an arrow's expression body is one `return`.
    pub body: Vec<Stmt>,
}

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Decl(Decl, Vec<Binding>),
    Function(Box<Function>),
    Expr(Expr),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    ForOf(Decl, Pattern, Expr, Box<Stmt>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    While(Expr, Box<Stmt>),
    Break(Pos),
    Continue(Pos),
    Return(Pos, Option<Expr>),
    Throw(Pos, Expr),
    Try(Vec<Stmt>, Option<Pattern>, Vec<Stmt>),
    Empty,
}

/// An array element or call argument.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Value(Expr),
    Spread(Expr),
}

/// An object literal's entry.
#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    Value(Key, Expr),
    Spread(Expr),
}

/// A prefix operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unary {
    Not,
    Neg,
    Plus,
    Typeof,
}

/// A binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A short-circuit operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logic {
    And,
    Or,
    Nullish,
}

/// An assignment operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assign {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    And,
    Or,
    Nullish,
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    Str(String),
    Template(Vec<String>, Vec<Expr>),
    Bool(bool),
    Null,
    Name(Pos, String),
    Array(Vec<Item>),
    Object(Vec<Prop>),
    Function(Box<Function>),
    Unary(Pos, Unary, Box<Expr>),
    Update(Pos, bool, bool, Box<Expr>),
    Binary(Pos, Binary, Box<Expr>, Box<Expr>),
    NullCheck(Pos, bool, Box<Expr>),
    Logic(Pos, Logic, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign(Pos, Assign, Box<Expr>, Box<Expr>),
    Member(Pos, Box<Expr>, String, bool),
    Index(Pos, Box<Expr>, Box<Expr>, bool),
    Call(Pos, Box<Expr>, Vec<Item>, bool),
    Await(Pos, Box<Expr>),
}
