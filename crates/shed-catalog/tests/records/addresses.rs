use shed_catalog::Catalog;

const SITES: [(&str, bool); 7] = [
    ("[session.brief]\nat = \"AT\"\n", true),
    (
        "[session.brief]\nat = \"meta.b\"\nset = { \"AT\" = 1 }\n",
        false,
    ),
    ("[session.hide.set]\n\"AT\" = 1\n", false),
    ("[session.ask.set]\n\"AT\" = 1\n", false),
    ("[session.tools]\nat = \"AT\"\nlist = \"kept\"\n", false),
    ("[session.builtins]\nweb = { flag = \"AT\" }\n", false),
    ("[session]\nsettings = \"AT\"\n", false),
];

fn refusal(toml: &str) -> Option<String> {
    Catalog::default().over("x", toml).err()
}

#[test]
fn only_the_brief_or_a_text_constant_may_be_a_whole_variable() {
    for (site, text) in SITES {
        let whole = refusal(&site.replace("AT", "env.V"));
        let want = "x: x: [session] env.V is a variable and takes text only";
        assert_eq!(whole.as_deref(), (!text).then_some(want), "{site}");
        for inner in ["env.V.a", "meta.a"] {
            assert_eq!(refusal(&site.replace("AT", inner)), None, "{site}");
        }
        let constant = site.replace("AT", "env.V").replace("= 1", "= \"t\"");
        if constant.contains("\"t\"") {
            assert_eq!(refusal(&constant), None, "{constant}");
        }
    }
}

#[test]
fn a_variable_is_text_or_an_object_whichever_table_sets_it() {
    let brief = "[session.brief]\nat = \"env.V\"\n";
    let list = "[session.ask.list]\nat = \"AT\"\ntools = [\"T\"]\n[session.tools]\nat = \"meta.t\"\nlist = \"kept\"\n";
    let others = SITES.iter().map(|(site, _)| *site).chain([list]);
    for site in others.filter(|s| !s.starts_with("[session.brief]")) {
        let with = |at: &str| {
            let table = site.replace("AT", at);
            if table.starts_with("[session]") {
                format!("{table}{brief}")
            } else {
                format!("{brief}{table}")
            }
        };
        let want = "x: x: [session] env.V is set both as text and as an object";
        assert_eq!(refusal(&with("env.V.a")).as_deref(), Some(want), "{site}");
        assert_eq!(refusal(&with("env.W.a")), None, "{site}");
    }
}

#[test]
fn an_id_left_out_or_empty_is_the_agents_name() {
    let id = |toml: &str| {
        let catalog = Catalog::default().over("solo", toml).unwrap_or_default();
        catalog
            .iter()
            .map(|e| e.provider.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(id("login = \"l\""), ["solo"]);
    assert_eq!(id("id = \"\""), ["solo"]);
    assert_eq!(id("id = \"own\""), ["own"]);
}
