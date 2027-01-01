/// The account flow, from `flows/account.md`.
pub mod account {
    use super::{Clock, Do, FlowName, Owner, Row, Table, Within};

    /// A state of the account flow; the wire value is its name.
    #[cfg_attr(false, record)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "schema", serde(rename_all = "snake_case"))]
    pub enum State {
        #[doc = "`signed_out`"]
        SignedOut,
        #[doc = "`signed_in`"]
        SignedIn,
        #[doc = "`at_limit`"]
        AtLimit,
        #[doc = "`switched`"]
        Switched,
    }

    /// A fact the account flow takes, with its source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Fact {
        #[doc = "`in`, from `store`"]
        In,
        #[doc = "`out`, from `store`"]
        Out,
        #[doc = "`limited`, from `store`"]
        Limited,
        #[doc = "`reset`, from `store`"]
        Reset,
        #[doc = "`moved`, from `runs`"]
        Moved,
        #[doc = "`gave_up`, from `clock`"]
        GaveUp,
    }

    /// An action a row of the account flow runs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Action {
        #[doc = "`switch`"]
        Switch,
    }

    /// The account flow's table, from `flows/account.md`.
    #[derive(Debug, Clone, Copy)]
    pub struct Account;

    const A1: Row<Account> = Row { id: "A1", next: Some(State::SignedIn), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const A2: Row<Account> = Row { id: "A2", next: None, act: Do::Nothing, clock: None };
    const A3: Row<Account> = Row { id: "A3", next: Some(State::SignedOut), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const A4: Row<Account> = Row { id: "A4", next: Some(State::AtLimit), act: Do::Act(Action::Switch), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(30), or: "no-switch" }) };
    const A5: Row<Account> = Row { id: "A5", next: None, act: Do::Nothing, clock: None };
    const A6: Row<Account> = Row { id: "A6", next: Some(State::Switched), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const A7: Row<Account> = Row { id: "A7", next: Some(State::SignedIn), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const A8: Row<Account> = Row { id: "A8", next: Some(State::SignedOut), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const A9: Row<Account> = Row { id: "A9", next: None, act: Do::Nothing, clock: None };
    const A10: Row<Account> = Row { id: "A10", next: None, act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const A11: Row<Account> = Row { id: "A11", next: None, act: Do::Nothing, clock: None };
    const A12: Row<Account> = Row { id: "A12", next: None, act: Do::Never, clock: None };

    impl Table for Account {
        type State = State;
        type Fact = Fact;
        type Action = Action;
        const NAME: FlowName = FlowName::Account;
        const START: State = State::SignedOut;
        const GAVE_UP: Fact = Fact::GaveUp;
        const ROWS: &'static [Row<Self>] = &[A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12];
        const FACTS: &'static [Fact] = &[Fact::In, Fact::Out, Fact::Limited, Fact::Reset, Fact::Moved, Fact::GaveUp];

        fn row(state: State, fact: Fact) -> &'static Row<Self> {
            match (state, fact) {
                (State::SignedOut, Fact::In) => &A1,
                (State::SignedOut, Fact::Out | Fact::Limited | Fact::Reset | Fact::Moved) => &A2,
                (State::SignedIn, Fact::Out) => &A3,
                (State::SignedIn, Fact::Limited) => &A4,
                (State::SignedIn, Fact::In | Fact::Reset | Fact::Moved) => &A5,
                (State::AtLimit, Fact::Moved) => &A6,
                (State::AtLimit | State::Switched, Fact::Reset) => &A7,
                (State::AtLimit | State::Switched, Fact::Out) => &A8,
                (State::AtLimit, Fact::In | Fact::Limited) => &A9,
                (State::AtLimit, Fact::GaveUp) => &A10,
                (State::Switched, Fact::In | Fact::Limited | Fact::Moved) => &A11,
                (State::SignedOut | State::SignedIn | State::Switched, Fact::GaveUp) => &A12,
            }
        }
    }

    impl shed_record::Unit for State {
        const NAME: &'static str = "State";
        const WIRE: &'static [&'static str] = &["signed_out", "signed_in", "at_limit", "switched"];

        fn nth(at: usize) -> ::core::option::Option<Self> {
            match at {
                0 => ::core::option::Option::Some(Self::SignedOut),
                1 => ::core::option::Option::Some(Self::SignedIn),
                2 => ::core::option::Option::Some(Self::AtLimit),
                3 => ::core::option::Option::Some(Self::Switched),
                _ => ::core::option::Option::None,
            }
        }

        fn wire(&self) -> (u32, &'static str) {
            match self {
                Self::SignedOut => (0, "signed_out"),
                Self::SignedIn => (1, "signed_in"),
                Self::AtLimit => (2, "at_limit"),
                Self::Switched => (3, "switched"),
            }
        }
    }
    shed_record::codec!(State: write_unit, read_unit);
}
/// The drain flow, from `flows/drain.md`.
pub mod drain {
    use super::{Clock, Do, FlowName, Owner, Row, Table, Within};

    /// A state of the drain flow; the wire value is its name.
    #[cfg_attr(false, record)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "schema", serde(rename_all = "snake_case"))]
    pub enum State {
        #[doc = "`serving`"]
        Serving,
        #[doc = "`draining`"]
        Draining,
    }

    /// A fact the drain flow takes, with its source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Fact {
        #[doc = "`drain`, from `call`"]
        Drain,
        #[doc = "`lift`, from `call`"]
        Lift,
        #[doc = "`gave_up`, from `clock`"]
        GaveUp,
    }

    /// An action a row of the drain flow runs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Action {
        #[doc = "`end-spares`"]
        EndSpares,
    }

    /// The drain flow's table, from `flows/drain.md`.
    #[derive(Debug, Clone, Copy)]
    pub struct Drain;

    const D1: Row<Drain> = Row { id: "D1", next: Some(State::Draining), act: Do::Act(Action::EndSpares), clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const D2: Row<Drain> = Row { id: "D2", next: Some(State::Serving), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const D3: Row<Drain> = Row { id: "D3", next: None, act: Do::Nothing, clock: None };
    const D4: Row<Drain> = Row { id: "D4", next: None, act: Do::Nothing, clock: None };
    const D5: Row<Drain> = Row { id: "D5", next: None, act: Do::Never, clock: None };

    impl Table for Drain {
        type State = State;
        type Fact = Fact;
        type Action = Action;
        const NAME: FlowName = FlowName::Drain;
        const START: State = State::Serving;
        const GAVE_UP: Fact = Fact::GaveUp;
        const ROWS: &'static [Row<Self>] = &[D1, D2, D3, D4, D5];
        const FACTS: &'static [Fact] = &[Fact::Drain, Fact::Lift, Fact::GaveUp];

        fn row(state: State, fact: Fact) -> &'static Row<Self> {
            match (state, fact) {
                (State::Serving, Fact::Drain) => &D1,
                (State::Draining, Fact::Lift) => &D2,
                (State::Serving, Fact::Lift) => &D3,
                (State::Draining, Fact::Drain) => &D4,
                (State::Serving | State::Draining, Fact::GaveUp) => &D5,
            }
        }
    }

    impl shed_record::Unit for State {
        const NAME: &'static str = "State";
        const WIRE: &'static [&'static str] = &["serving", "draining"];

        fn nth(at: usize) -> ::core::option::Option<Self> {
            match at {
                0 => ::core::option::Option::Some(Self::Serving),
                1 => ::core::option::Option::Some(Self::Draining),
                _ => ::core::option::Option::None,
            }
        }

        fn wire(&self) -> (u32, &'static str) {
            match self {
                Self::Serving => (0, "serving"),
                Self::Draining => (1, "draining"),
            }
        }
    }
    shed_record::codec!(State: write_unit, read_unit);
}
/// The key flow, from `flows/key.md`.
pub mod key {
    use super::{Clock, Do, FlowName, Owner, Row, Table, Within};

    /// A state of the key flow; the wire value is its name.
    #[cfg_attr(false, record)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "schema", serde(rename_all = "snake_case"))]
    pub enum State {
        #[doc = "`issued`"]
        Issued,
        #[doc = "`in_use`"]
        InUse,
        #[doc = "`ended`"]
        Ended,
    }

    /// A fact the key flow takes, with its source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Fact {
        #[doc = "`started`, from `there`"]
        Started,
        #[doc = "`refused`, from `there`"]
        Refused,
        #[doc = "`alive`, from `there`"]
        Alive,
        #[doc = "`gone`, from `there`"]
        Gone,
        #[doc = "`unknown`, from `there`"]
        Unknown,
        #[doc = "`revoke`, from `call`"]
        Revoke,
        #[doc = "`gave_up`, from `clock`"]
        GaveUp,
    }

    /// An action a row of the key flow runs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Action {
        #[doc = "`find`"]
        Find,
    }

    /// The key flow's table, from `flows/key.md`.
    #[derive(Debug, Clone, Copy)]
    pub struct Key;

    const K1: Row<Key> = Row { id: "K1", next: Some(State::InUse), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const K2: Row<Key> = Row { id: "K2", next: Some(State::Ended), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const K3: Row<Key> = Row { id: "K3", next: None, act: Do::Act(Action::Find), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(60), or: "key-unknown" }) };
    const K4: Row<Key> = Row { id: "K4", next: Some(State::Ended), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const K5: Row<Key> = Row { id: "K5", next: None, act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const K6: Row<Key> = Row { id: "K6", next: Some(State::Ended), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const K7: Row<Key> = Row { id: "K7", next: None, act: Do::Nothing, clock: None };
    const K8: Row<Key> = Row { id: "K8", next: None, act: Do::Never, clock: None };
    const K9: Row<Key> = Row { id: "K9", next: None, act: Do::Nothing, clock: None };
    const K10: Row<Key> = Row { id: "K10", next: None, act: Do::Never, clock: None };

    impl Table for Key {
        type State = State;
        type Fact = Fact;
        type Action = Action;
        const NAME: FlowName = FlowName::Key;
        const START: State = State::Issued;
        const GAVE_UP: Fact = Fact::GaveUp;
        const ROWS: &'static [Row<Self>] = &[K1, K2, K3, K4, K5, K6, K7, K8, K9, K10];
        const FACTS: &'static [Fact] = &[Fact::Started, Fact::Refused, Fact::Alive, Fact::Gone, Fact::Unknown, Fact::Revoke, Fact::GaveUp];

        fn row(state: State, fact: Fact) -> &'static Row<Self> {
            match (state, fact) {
                (State::Issued, Fact::Started | Fact::Alive) => &K1,
                (State::Issued, Fact::Refused | Fact::Gone) => &K2,
                (State::Issued, Fact::Unknown) => &K3,
                (State::Issued | State::InUse, Fact::Revoke) => &K4,
                (State::Issued, Fact::GaveUp) => &K5,
                (State::InUse, Fact::Gone) => &K6,
                (State::InUse, Fact::Started | Fact::Alive | Fact::Unknown) => &K7,
                (State::InUse, Fact::Refused | Fact::GaveUp) => &K8,
                (State::Ended, Fact::Started | Fact::Refused | Fact::Alive | Fact::Gone | Fact::Unknown | Fact::Revoke) => &K9,
                (State::Ended, Fact::GaveUp) => &K10,
            }
        }
    }

    impl shed_record::Unit for State {
        const NAME: &'static str = "State";
        const WIRE: &'static [&'static str] = &["issued", "in_use", "ended"];

        fn nth(at: usize) -> ::core::option::Option<Self> {
            match at {
                0 => ::core::option::Option::Some(Self::Issued),
                1 => ::core::option::Option::Some(Self::InUse),
                2 => ::core::option::Option::Some(Self::Ended),
                _ => ::core::option::Option::None,
            }
        }

        fn wire(&self) -> (u32, &'static str) {
            match self {
                Self::Issued => (0, "issued"),
                Self::InUse => (1, "in_use"),
                Self::Ended => (2, "ended"),
            }
        }
    }
    shed_record::codec!(State: write_unit, read_unit);
}
/// The link flow, from `flows/link.md`.
pub mod link {
    use super::{Clock, Do, FlowName, Owner, Row, Table, Within};

    /// A state of the link flow; the wire value is its name.
    #[cfg_attr(false, record)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "schema", serde(rename_all = "snake_case"))]
    pub enum State {
        #[doc = "`down`"]
        Down,
        #[doc = "`reconnecting`"]
        Reconnecting,
        #[doc = "`up`"]
        Up,
        #[doc = "`slow`"]
        Slow,
        #[doc = "`hung`"]
        Hung,
    }

    /// A fact the link flow takes, with its source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Fact {
        #[doc = "`dialed`, from `ssh`"]
        Dialed,
        #[doc = "`dial_failed`, from `ssh`"]
        DialFailed,
        #[doc = "`refused`, from `ssh`"]
        Refused,
        #[doc = "`beat`, from `ssh`"]
        Beat,
        #[doc = "`steady`, from `ssh`"]
        Steady,
        #[doc = "`late`, from `ssh`"]
        Late,
        #[doc = "`call_late`, from `ssh`"]
        CallLate,
        #[doc = "`silent`, from `ssh`"]
        Silent,
        #[doc = "`closed`, from `ssh`"]
        Closed,
        #[doc = "`gave_up`, from `clock`"]
        GaveUp,
    }

    /// An action a row of the link flow runs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Action {
        #[doc = "`learn`"]
        Learn,
        #[doc = "`dial`"]
        Dial,
        #[doc = "`fresh`"]
        Fresh,
        #[doc = "`cut`"]
        Cut,
    }

    /// The link flow's table, from `flows/link.md`.
    #[derive(Debug, Clone, Copy)]
    pub struct Link;

    const L1: Row<Link> = Row { id: "L1", next: Some(State::Up), act: Do::Act(Action::Learn), clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const L2: Row<Link> = Row { id: "L2", next: None, act: Do::Act(Action::Dial), clock: Some(Clock { owner: Owner::Shed, within: Within::Every(60), or: "-" }) };
    const L3: Row<Link> = Row { id: "L3", next: None, act: Do::Never, clock: None };
    const L4: Row<Link> = Row { id: "L4", next: Some(State::Up), act: Do::Act(Action::Learn), clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const L5: Row<Link> = Row { id: "L5", next: None, act: Do::Nothing, clock: None };
    const L6: Row<Link> = Row { id: "L6", next: Some(State::Down), act: Do::Act(Action::Dial), clock: Some(Clock { owner: Owner::Shed, within: Within::Every(60), or: "-" }) };
    const L7: Row<Link> = Row { id: "L7", next: Some(State::Down), act: Do::Act(Action::Dial), clock: Some(Clock { owner: Owner::Shed, within: Within::Every(60), or: "-" }) };
    const L8: Row<Link> = Row { id: "L8", next: None, act: Do::Nothing, clock: None };
    const L9: Row<Link> = Row { id: "L9", next: None, act: Do::Nothing, clock: None };
    const L10: Row<Link> = Row { id: "L10", next: Some(State::Slow), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const L11: Row<Link> = Row { id: "L11", next: Some(State::Slow), act: Do::Act(Action::Fresh), clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const L12: Row<Link> = Row { id: "L12", next: Some(State::Hung), act: Do::Act(Action::Cut), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(5), or: "cut-stuck" }) };
    const L13: Row<Link> = Row { id: "L13", next: Some(State::Reconnecting), act: Do::Act(Action::Dial), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(20), or: "link-down" }) };
    const L14: Row<Link> = Row { id: "L14", next: None, act: Do::Never, clock: None };
    const L15: Row<Link> = Row { id: "L15", next: Some(State::Up), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const L16: Row<Link> = Row { id: "L16", next: None, act: Do::Nothing, clock: None };
    const L17: Row<Link> = Row { id: "L17", next: None, act: Do::Nothing, clock: None };
    const L18: Row<Link> = Row { id: "L18", next: Some(State::Reconnecting), act: Do::Act(Action::Dial), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(20), or: "link-down" }) };
    const L19: Row<Link> = Row { id: "L19", next: None, act: Do::Never, clock: None };

    impl Table for Link {
        type State = State;
        type Fact = Fact;
        type Action = Action;
        const NAME: FlowName = FlowName::Link;
        const START: State = State::Down;
        const GAVE_UP: Fact = Fact::GaveUp;
        const ROWS: &'static [Row<Self>] = &[L1, L2, L3, L4, L5, L6, L7, L8, L9, L10, L11, L12, L13, L14, L15, L16, L17, L18, L19];
        const FACTS: &'static [Fact] = &[Fact::Dialed, Fact::DialFailed, Fact::Refused, Fact::Beat, Fact::Steady, Fact::Late, Fact::CallLate, Fact::Silent, Fact::Closed, Fact::GaveUp];

        fn row(state: State, fact: Fact) -> &'static Row<Self> {
            match (state, fact) {
                (State::Down, Fact::Dialed) => &L1,
                (State::Down, Fact::DialFailed | Fact::Refused) => &L2,
                (State::Down, Fact::Beat | Fact::Steady | Fact::Late | Fact::CallLate | Fact::Silent | Fact::Closed | Fact::GaveUp) => &L3,
                (State::Reconnecting, Fact::Dialed) => &L4,
                (State::Reconnecting, Fact::DialFailed) => &L5,
                (State::Reconnecting, Fact::Refused) => &L6,
                (State::Reconnecting, Fact::GaveUp) => &L7,
                (State::Reconnecting, Fact::Beat | Fact::Steady | Fact::Late | Fact::CallLate | Fact::Silent | Fact::Closed) => &L8,
                (State::Up, Fact::Beat | Fact::Steady) => &L9,
                (State::Up, Fact::Late) => &L10,
                (State::Up | State::Slow, Fact::CallLate) => &L11,
                (State::Up | State::Slow, Fact::Silent) => &L12,
                (State::Up | State::Slow | State::Hung, Fact::Closed) => &L13,
                (State::Up | State::Slow | State::Hung, Fact::Dialed | Fact::DialFailed | Fact::Refused) => &L14,
                (State::Slow, Fact::Steady) => &L15,
                (State::Slow, Fact::Beat | Fact::Late) => &L16,
                (State::Hung, Fact::Beat | Fact::Steady | Fact::Late | Fact::CallLate | Fact::Silent) => &L17,
                (State::Hung, Fact::GaveUp) => &L18,
                (State::Up | State::Slow, Fact::GaveUp) => &L19,
            }
        }
    }

    impl shed_record::Unit for State {
        const NAME: &'static str = "State";
        const WIRE: &'static [&'static str] = &["down", "reconnecting", "up", "slow", "hung"];

        fn nth(at: usize) -> ::core::option::Option<Self> {
            match at {
                0 => ::core::option::Option::Some(Self::Down),
                1 => ::core::option::Option::Some(Self::Reconnecting),
                2 => ::core::option::Option::Some(Self::Up),
                3 => ::core::option::Option::Some(Self::Slow),
                4 => ::core::option::Option::Some(Self::Hung),
                _ => ::core::option::Option::None,
            }
        }

        fn wire(&self) -> (u32, &'static str) {
            match self {
                Self::Down => (0, "down"),
                Self::Reconnecting => (1, "reconnecting"),
                Self::Up => (2, "up"),
                Self::Slow => (3, "slow"),
                Self::Hung => (4, "hung"),
            }
        }
    }
    shed_record::codec!(State: write_unit, read_unit);
}
/// The machine flow, from `flows/machine.md`.
pub mod machine {
    use super::{Clock, Do, FlowName, Owner, Row, Table, Within};

    /// A state of the machine flow; the wire value is its name.
    #[cfg_attr(false, record)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "schema", serde(rename_all = "snake_case"))]
    pub enum State {
        #[doc = "`removed`"]
        Removed,
        #[doc = "`added`"]
        Added,
        #[doc = "`up`"]
        Up,
        #[doc = "`offline`"]
        Offline,
        #[doc = "`draining`"]
        Draining,
        #[doc = "`key_changed`"]
        KeyChanged,
    }

    /// A fact the machine flow takes, with its source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Fact {
        #[doc = "`add`, from `call`"]
        Add,
        #[doc = "`change`, from `call`"]
        Change,
        #[doc = "`rm`, from `call`"]
        Rm,
        #[doc = "`listed`, from `list`"]
        Listed,
        #[doc = "`unlisted`, from `list`"]
        Unlisted,
        #[doc = "`link_up`, from `link`"]
        LinkUp,
        #[doc = "`link_down`, from `link`"]
        LinkDown,
        #[doc = "`key_mismatch`, from `link`"]
        KeyMismatch,
        #[doc = "`draining`, from `stats`"]
        Draining,
        #[doc = "`serving`, from `stats`"]
        Serving,
        #[doc = "`gave_up`, from `clock`"]
        GaveUp,
    }

    /// An action a row of the machine flow runs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Action {
        #[doc = "`link`"]
        Link,
        #[doc = "`relink`"]
        Relink,
        #[doc = "`unlink`"]
        Unlink,
        #[doc = "`hold`"]
        Hold,
    }

    /// The machine flow's table, from `flows/machine.md`.
    #[derive(Debug, Clone, Copy)]
    pub struct Machine;

    const M1: Row<Machine> = Row { id: "M1", next: Some(State::Added), act: Do::Act(Action::Link), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(120), or: "never-up" }) };
    const M2: Row<Machine> = Row { id: "M2", next: None, act: Do::Nothing, clock: None };
    const M3: Row<Machine> = Row { id: "M3", next: None, act: Do::Never, clock: None };
    const M4: Row<Machine> = Row { id: "M4", next: Some(State::Up), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const M5: Row<Machine> = Row { id: "M5", next: Some(State::Offline), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const M6: Row<Machine> = Row { id: "M6", next: Some(State::Offline), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const M7: Row<Machine> = Row { id: "M7", next: None, act: Do::Nothing, clock: None };
    const M8: Row<Machine> = Row { id: "M8", next: Some(State::Added), act: Do::Act(Action::Relink), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(120), or: "never-up" }) };
    const M9: Row<Machine> = Row { id: "M9", next: Some(State::Removed), act: Do::Act(Action::Unlink), clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const M10: Row<Machine> = Row { id: "M10", next: Some(State::KeyChanged), act: Do::Act(Action::Hold), clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const M11: Row<Machine> = Row { id: "M11", next: None, act: Do::Nothing, clock: None };
    const M12: Row<Machine> = Row { id: "M12", next: None, act: Do::Nothing, clock: None };
    const M13: Row<Machine> = Row { id: "M13", next: Some(State::Draining), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Secs(3600), or: "drain-slow" }) };
    const M14: Row<Machine> = Row { id: "M14", next: Some(State::Up), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const M15: Row<Machine> = Row { id: "M15", next: None, act: Do::Nothing, clock: None };
    const M16: Row<Machine> = Row { id: "M16", next: Some(State::Up), act: Do::Nothing, clock: Some(Clock { owner: Owner::Shed, within: Within::Rest, or: "-" }) };
    const M17: Row<Machine> = Row { id: "M17", next: None, act: Do::Nothing, clock: None };
    const M18: Row<Machine> = Row { id: "M18", next: None, act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const M19: Row<Machine> = Row { id: "M19", next: None, act: Do::Nothing, clock: None };
    const M20: Row<Machine> = Row { id: "M20", next: None, act: Do::Never, clock: None };

    impl Table for Machine {
        type State = State;
        type Fact = Fact;
        type Action = Action;
        const NAME: FlowName = FlowName::Machine;
        const START: State = State::Removed;
        const GAVE_UP: Fact = Fact::GaveUp;
        const ROWS: &'static [Row<Self>] = &[M1, M2, M3, M4, M5, M6, M7, M8, M9, M10, M11, M12, M13, M14, M15, M16, M17, M18, M19, M20];
        const FACTS: &'static [Fact] = &[Fact::Add, Fact::Change, Fact::Rm, Fact::Listed, Fact::Unlisted, Fact::LinkUp, Fact::LinkDown, Fact::KeyMismatch, Fact::Draining, Fact::Serving, Fact::GaveUp];

        fn row(state: State, fact: Fact) -> &'static Row<Self> {
            match (state, fact) {
                (State::Removed, Fact::Add | Fact::Change | Fact::Listed) => &M1,
                (State::Removed, Fact::Rm | Fact::Unlisted) => &M2,
                (State::Removed, Fact::LinkUp | Fact::LinkDown | Fact::KeyMismatch | Fact::Draining | Fact::Serving | Fact::GaveUp) => &M3,
                (State::Added, Fact::LinkUp) => &M4,
                (State::Added | State::Up | State::Draining, Fact::LinkDown) => &M5,
                (State::Added, Fact::GaveUp) => &M6,
                (State::Added | State::Up | State::Offline | State::Draining | State::KeyChanged, Fact::Add | Fact::Listed) => &M7,
                (State::Added | State::Up | State::Offline | State::Draining | State::KeyChanged, Fact::Change) => &M8,
                (State::Added | State::Up | State::Offline | State::Draining | State::KeyChanged, Fact::Rm | Fact::Unlisted) => &M9,
                (State::Added | State::Up | State::Offline | State::Draining, Fact::KeyMismatch) => &M10,
                (State::Added, Fact::Draining | Fact::Serving) => &M11,
                (State::Up, Fact::LinkUp | Fact::Serving) => &M12,
                (State::Up, Fact::Draining) => &M13,
                (State::Offline, Fact::LinkUp) => &M14,
                (State::Offline, Fact::LinkDown | Fact::Draining | Fact::Serving) => &M15,
                (State::Draining, Fact::Serving) => &M16,
                (State::Draining, Fact::LinkUp | Fact::Draining) => &M17,
                (State::Draining, Fact::GaveUp) => &M18,
                (State::KeyChanged, Fact::LinkUp | Fact::LinkDown | Fact::KeyMismatch | Fact::Draining | Fact::Serving) => &M19,
                (State::Up | State::Offline | State::KeyChanged, Fact::GaveUp) => &M20,
            }
        }
    }

    impl shed_record::Unit for State {
        const NAME: &'static str = "State";
        const WIRE: &'static [&'static str] = &["removed", "added", "up", "offline", "draining", "key_changed"];

        fn nth(at: usize) -> ::core::option::Option<Self> {
            match at {
                0 => ::core::option::Option::Some(Self::Removed),
                1 => ::core::option::Option::Some(Self::Added),
                2 => ::core::option::Option::Some(Self::Up),
                3 => ::core::option::Option::Some(Self::Offline),
                4 => ::core::option::Option::Some(Self::Draining),
                5 => ::core::option::Option::Some(Self::KeyChanged),
                _ => ::core::option::Option::None,
            }
        }

        fn wire(&self) -> (u32, &'static str) {
            match self {
                Self::Removed => (0, "removed"),
                Self::Added => (1, "added"),
                Self::Up => (2, "up"),
                Self::Offline => (3, "offline"),
                Self::Draining => (4, "draining"),
                Self::KeyChanged => (5, "key_changed"),
            }
        }
    }
    shed_record::codec!(State: write_unit, read_unit);
}
/// The terminal flow, from `flows/terminal.md`.
pub mod terminal {
    use crate::ErrorCode;
    use super::{Clock, Do, FlowName, Owner, Row, Table, Within};

    /// A state of the terminal flow; the wire value is its name.
    #[cfg_attr(false, record)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "schema", serde(rename_all = "snake_case"))]
    pub enum State {
        #[doc = "`free`"]
        Free,
        #[doc = "`starting`"]
        Starting,
        #[doc = "`running`"]
        Running,
        #[doc = "`asleep`"]
        Asleep,
        #[doc = "`done`"]
        Done,
        #[doc = "`exited`"]
        Exited,
        #[doc = "`gone`"]
        Gone,
    }

    /// A fact the terminal flow takes, with its source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Fact {
        #[doc = "`run`, from `call`"]
        Run,
        #[doc = "`replace`, from `call`"]
        Replace,
        #[doc = "`input`, from `call`"]
        Input,
        #[doc = "`kill`, from `call`"]
        Kill,
        #[doc = "`rm`, from `call`"]
        Rm,
        #[doc = "`exit`, from `process`"]
        Exit,
        #[doc = "`lost`, from `process`"]
        Lost,
        #[doc = "`empty`, from `process`"]
        Empty,
        #[doc = "`ready`, from `program`"]
        Ready,
        #[doc = "`working`, from `program`"]
        Working,
        #[doc = "`done`, from `program`"]
        Done,
        #[doc = "`slept`, from `program`"]
        Slept,
        #[doc = "`expired`, from `record`"]
        Expired,
        #[doc = "`gave_up`, from `clock`"]
        GaveUp,
    }

    /// An action a row of the terminal flow runs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Action {
        #[doc = "`start`"]
        Start,
        #[doc = "`pass`"]
        Pass,
        #[doc = "`end-tree`"]
        EndTree,
        #[doc = "`wake`"]
        Wake,
        #[doc = "`clear`"]
        Clear,
        #[doc = "`restart`"]
        Restart,
    }

    /// The terminal flow's table, from `flows/terminal.md`.
    #[derive(Debug, Clone, Copy)]
    pub struct Terminal;

    const T1: Row<Terminal> = Row { id: "T1", next: Some(State::Starting), act: Do::Act(Action::Start), clock: Some(Clock { owner: Owner::Program, within: Within::Secs(180), or: "start-slow" }) };
    const T2: Row<Terminal> = Row { id: "T2", next: None, act: Do::Refuse(ErrorCode::NoSuchTerminal), clock: None };
    const T3: Row<Terminal> = Row { id: "T3", next: None, act: Do::Never, clock: None };
    const T4: Row<Terminal> = Row { id: "T4", next: Some(State::Running), act: Do::Nothing, clock: Some(Clock { owner: Owner::Program, within: Within::Rest, or: "-" }) };
    const T5: Row<Terminal> = Row { id: "T5", next: Some(State::Done), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T6: Row<Terminal> = Row { id: "T6", next: Some(State::Asleep), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T7: Row<Terminal> = Row { id: "T7", next: None, act: Do::Act(Action::Pass), clock: None };
    const T8: Row<Terminal> = Row { id: "T8", next: None, act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T9: Row<Terminal> = Row { id: "T9", next: Some(State::Exited), act: Do::Act(Action::EndTree), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(10), or: "tree-left" }) };
    const T10: Row<Terminal> = Row { id: "T10", next: None, act: Do::Act(Action::EndTree), clock: Some(Clock { owner: Owner::Shed, within: Within::Secs(10), or: "kill-stuck" }) };
    const T11: Row<Terminal> = Row { id: "T11", next: None, act: Do::Refuse(ErrorCode::NameTaken), clock: None };
    const T12: Row<Terminal> = Row { id: "T12", next: None, act: Do::Refuse(ErrorCode::StillRunning), clock: None };
    const T13: Row<Terminal> = Row { id: "T13", next: None, act: Do::Never, clock: None };
    const T14: Row<Terminal> = Row { id: "T14", next: None, act: Do::Act(Action::Pass), clock: None };
    const T15: Row<Terminal> = Row { id: "T15", next: None, act: Do::Nothing, clock: None };
    const T16: Row<Terminal> = Row { id: "T16", next: Some(State::Done), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T17: Row<Terminal> = Row { id: "T17", next: Some(State::Asleep), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T18: Row<Terminal> = Row { id: "T18", next: None, act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T19: Row<Terminal> = Row { id: "T19", next: Some(State::Running), act: Do::Act(Action::Pass), clock: Some(Clock { owner: Owner::Program, within: Within::Rest, or: "-" }) };
    const T20: Row<Terminal> = Row { id: "T20", next: Some(State::Running), act: Do::Nothing, clock: Some(Clock { owner: Owner::Program, within: Within::Rest, or: "-" }) };
    const T21: Row<Terminal> = Row { id: "T21", next: None, act: Do::Nothing, clock: None };
    const T22: Row<Terminal> = Row { id: "T22", next: Some(State::Starting), act: Do::Act(Action::Wake), clock: Some(Clock { owner: Owner::Program, within: Within::Secs(180), or: "start-slow" }) };
    const T23: Row<Terminal> = Row { id: "T23", next: Some(State::Running), act: Do::Nothing, clock: Some(Clock { owner: Owner::Program, within: Within::Rest, or: "-" }) };
    const T24: Row<Terminal> = Row { id: "T24", next: Some(State::Done), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T25: Row<Terminal> = Row { id: "T25", next: None, act: Do::Nothing, clock: None };
    const T26: Row<Terminal> = Row { id: "T26", next: Some(State::Gone), act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T27: Row<Terminal> = Row { id: "T27", next: Some(State::Free), act: Do::Act(Action::Clear), clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T28: Row<Terminal> = Row { id: "T28", next: Some(State::Starting), act: Do::Act(Action::Restart), clock: Some(Clock { owner: Owner::Program, within: Within::Secs(180), or: "start-slow" }) };
    const T29: Row<Terminal> = Row { id: "T29", next: None, act: Do::Refuse(ErrorCode::NameTaken), clock: None };
    const T30: Row<Terminal> = Row { id: "T30", next: None, act: Do::Refuse(ErrorCode::NoSuchTerminal), clock: None };
    const T31: Row<Terminal> = Row { id: "T31", next: None, act: Do::Nothing, clock: None };
    const T32: Row<Terminal> = Row { id: "T32", next: None, act: Do::Never, clock: None };
    const T33: Row<Terminal> = Row { id: "T33", next: None, act: Do::Nothing, clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T34: Row<Terminal> = Row { id: "T34", next: Some(State::Free), act: Do::Act(Action::Clear), clock: Some(Clock { owner: Owner::Caller, within: Within::Rest, or: "-" }) };
    const T35: Row<Terminal> = Row { id: "T35", next: Some(State::Starting), act: Do::Act(Action::Restart), clock: Some(Clock { owner: Owner::Program, within: Within::Secs(180), or: "start-slow" }) };
    const T36: Row<Terminal> = Row { id: "T36", next: None, act: Do::Refuse(ErrorCode::NameTaken), clock: None };
    const T37: Row<Terminal> = Row { id: "T37", next: None, act: Do::Refuse(ErrorCode::NoSuchTerminal), clock: None };
    const T38: Row<Terminal> = Row { id: "T38", next: None, act: Do::Nothing, clock: None };
    const T39: Row<Terminal> = Row { id: "T39", next: None, act: Do::Never, clock: None };
    const T40: Row<Terminal> = Row { id: "T40", next: None, act: Do::Never, clock: None };

    impl Table for Terminal {
        type State = State;
        type Fact = Fact;
        type Action = Action;
        const NAME: FlowName = FlowName::Terminal;
        const START: State = State::Free;
        const GAVE_UP: Fact = Fact::GaveUp;
        const ROWS: &'static [Row<Self>] = &[T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16, T17, T18, T19, T20, T21, T22, T23, T24, T25, T26, T27, T28, T29, T30, T31, T32, T33, T34, T35, T36, T37, T38, T39, T40];
        const FACTS: &'static [Fact] = &[Fact::Run, Fact::Replace, Fact::Input, Fact::Kill, Fact::Rm, Fact::Exit, Fact::Lost, Fact::Empty, Fact::Ready, Fact::Working, Fact::Done, Fact::Slept, Fact::Expired, Fact::GaveUp];

        fn row(state: State, fact: Fact) -> &'static Row<Self> {
            match (state, fact) {
                (State::Free, Fact::Run | Fact::Replace) => &T1,
                (State::Free, Fact::Input | Fact::Kill | Fact::Rm) => &T2,
                (State::Free, Fact::Exit | Fact::Lost | Fact::Empty | Fact::Ready | Fact::Working | Fact::Done | Fact::Slept | Fact::Expired | Fact::GaveUp) => &T3,
                (State::Starting, Fact::Ready | Fact::Working) => &T4,
                (State::Starting, Fact::Done) => &T5,
                (State::Starting, Fact::Slept) => &T6,
                (State::Starting, Fact::Input) => &T7,
                (State::Starting, Fact::GaveUp) => &T8,
                (State::Starting | State::Running | State::Asleep | State::Done, Fact::Exit | Fact::Lost) => &T9,
                (State::Starting | State::Running | State::Asleep | State::Done, Fact::Kill) => &T10,
                (State::Starting | State::Running | State::Asleep | State::Done, Fact::Run | Fact::Replace) => &T11,
                (State::Starting | State::Running | State::Asleep | State::Done, Fact::Rm) => &T12,
                (State::Starting | State::Running | State::Asleep | State::Done, Fact::Empty | Fact::Expired) => &T13,
                (State::Running, Fact::Input) => &T14,
                (State::Running, Fact::Ready | Fact::Working) => &T15,
                (State::Running, Fact::Done) => &T16,
                (State::Running | State::Done, Fact::Slept) => &T17,
                (State::Running | State::Asleep | State::Done, Fact::GaveUp) => &T18,
                (State::Done, Fact::Input) => &T19,
                (State::Done, Fact::Working) => &T20,
                (State::Done, Fact::Ready | Fact::Done) => &T21,
                (State::Asleep, Fact::Input) => &T22,
                (State::Asleep, Fact::Ready | Fact::Working) => &T23,
                (State::Asleep, Fact::Done) => &T24,
                (State::Asleep, Fact::Slept) => &T25,
                (State::Exited, Fact::Empty) => &T26,
                (State::Exited, Fact::Rm) => &T27,
                (State::Exited, Fact::Replace) => &T28,
                (State::Exited, Fact::Run) => &T29,
                (State::Exited, Fact::Input) => &T30,
                (State::Exited, Fact::Kill | Fact::Ready | Fact::Working | Fact::Done | Fact::Slept | Fact::Expired) => &T31,
                (State::Exited, Fact::Exit | Fact::Lost) => &T32,
                (State::Exited, Fact::GaveUp) => &T33,
                (State::Gone, Fact::Rm | Fact::Expired) => &T34,
                (State::Gone, Fact::Replace) => &T35,
                (State::Gone, Fact::Run) => &T36,
                (State::Gone, Fact::Input) => &T37,
                (State::Gone, Fact::Kill | Fact::Empty | Fact::Ready | Fact::Working | Fact::Done | Fact::Slept) => &T38,
                (State::Gone, Fact::Exit | Fact::Lost) => &T39,
                (State::Gone, Fact::GaveUp) => &T40,
            }
        }
    }

    impl shed_record::Unit for State {
        const NAME: &'static str = "State";
        const WIRE: &'static [&'static str] = &["free", "starting", "running", "asleep", "done", "exited", "gone"];

        fn nth(at: usize) -> ::core::option::Option<Self> {
            match at {
                0 => ::core::option::Option::Some(Self::Free),
                1 => ::core::option::Option::Some(Self::Starting),
                2 => ::core::option::Option::Some(Self::Running),
                3 => ::core::option::Option::Some(Self::Asleep),
                4 => ::core::option::Option::Some(Self::Done),
                5 => ::core::option::Option::Some(Self::Exited),
                6 => ::core::option::Option::Some(Self::Gone),
                _ => ::core::option::Option::None,
            }
        }

        fn wire(&self) -> (u32, &'static str) {
            match self {
                Self::Free => (0, "free"),
                Self::Starting => (1, "starting"),
                Self::Running => (2, "running"),
                Self::Asleep => (3, "asleep"),
                Self::Done => (4, "done"),
                Self::Exited => (5, "exited"),
                Self::Gone => (6, "gone"),
            }
        }
    }
    shed_record::codec!(State: write_unit, read_unit);
}
