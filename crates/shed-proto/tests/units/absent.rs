macro_rules! typed {
    ($name:ident, $($maybe:tt)*) => {
        #[shed_record::record(Default)]
        pub struct $name {
            by_macro: $($maybe)*,
        }
    };
}

macro_rules! typed_whole {
    ($name:ident, $maybe:ty) => {
        typed!($name, $maybe);
    };
}

typed_whole!(Typed, std::option::Option<u32>);
typed_whole!(TypedTurbofish, std::option::Option::<u32>);
typed!(BareTurbofish, Option::<u32>);
typed!(StdTurbofish, std::option::Option::<u32>);
typed!(CoreTurbofish, core::option::Option::<u32>);
typed!(RootedStdTurbofish, ::std::option::Option::<u32>);
typed!(RootedCoreTurbofish, ::core::option::Option::<Vec<u32>>);

mod shadowed {
    #[shed_record::record(Default)]
    pub struct Option {
        of: u32,
    }

    #[shed_record::record(Default)]
    pub struct Plain {
        pub std: ::std::option::Option<u32>,
        pub core: ::core::option::Option<u32>,
        #[record(null)]
        pub own: Option,
    }

    #[shed_record::record(serde::Serialize, serde::Deserialize)]
    pub enum Tagged {
        Ended { code: ::std::option::Option<i32> },
    }
}

#[shed_record::record(Default)]
pub struct Paths {
    bare: Option<u32>,
    std: std::option::Option<u32>,
    core: core::option::Option<u32>,
    rooted_std: ::std::option::Option<u32>,
    pub(crate) rooted_core: ::core::option::Option<Vec<u32>>,
    #[record(null)]
    null: std::option::Option<u32>,
    list: Vec<std::option::Option<u32>>,
}

#[shed_record::record(serde::Serialize, serde::Deserialize)]
pub enum Event {
    Ended { code: std::option::Option<i32> },
}

#[test]
fn an_absent_option_is_left_out_by_any_of_its_paths_unless_marked_null() {
    let said = |paths: &Paths| serde_json::to_string(paths).unwrap();
    let none = Paths {
        list: vec![None],
        ..Paths::default()
    };
    assert_eq!(said(&none), r#"{"null":null,"list":[null]}"#);
    assert_eq!(serde_json::from_str::<Paths>(&said(&none)).unwrap(), none);
    let all = r#"{"bare":1,"std":2,"core":3,"rooted_std":4,"rooted_core":[5],"null":6,"list":[]}"#;
    assert_eq!(said(&serde_json::from_str(all).unwrap()), all);
}

#[test]
fn an_absent_option_is_left_out_of_a_variant_and_of_a_macros_field() {
    let ended = Event::Ended { code: None };
    assert_eq!(serde_json::to_string(&ended).unwrap(), r#"{"Ended":{}}"#);
    let typed = Typed::default();
    assert_eq!(serde_json::to_string(&typed).unwrap(), "{}");
}

#[test]
fn an_absent_option_is_left_out_when_a_turbofish_spells_it() {
    let said = [
        serde_json::to_string(&TypedTurbofish::default()),
        serde_json::to_string(&BareTurbofish::default()),
        serde_json::to_string(&StdTurbofish::default()),
        serde_json::to_string(&CoreTurbofish::default()),
        serde_json::to_string(&RootedStdTurbofish::default()),
        serde_json::to_string(&RootedCoreTurbofish::default()),
    ];
    assert_eq!(said.map(Result::unwrap), ["{}"; 6]);
}

#[test]
fn an_absent_option_is_left_out_where_the_name_option_is_shadowed() {
    let plain = shadowed::Plain::default();
    assert_eq!(
        serde_json::to_string(&plain).unwrap(),
        r#"{"own":{"of":0}}"#
    );
    let ended = shadowed::Tagged::Ended { code: None };
    assert_eq!(serde_json::to_string(&ended).unwrap(), r#"{"Ended":{}}"#);
}
