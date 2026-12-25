use super::*;

fn option(category: &str, on: &str) -> Value {
    json!({"id": category, "name": category, "category": category, "type": "select",
        "currentValue": on, "options": [{"value": on, "name": on}]})
}

fn options(rows: &[Value]) -> Vec<SessionConfigOption> {
    serde_json::from_value(json!(rows)).unwrap()
}

fn picks(launch: &Launch) -> (Option<&str>, Option<&str>, Option<&str>) {
    let env = launch.picks.first().map(|(_, value)| value.as_str());
    let (model, effort) = (&launch.session_model, &launch.session_effort);
    (env, model.as_deref(), effort.as_deref())
}

#[test]
fn a_confirmed_model_is_kept_where_the_pick_was_and_takes_its_own_effort() {
    let with = |env: bool, effort: Option<&str>| Launch {
        picks: Vec::from_iter(env.then(|| ("MODEL".to_owned(), "smart".to_owned()))),
        session_model: (!env).then(|| "smart".to_owned()),
        session_effort: effort.map(str::to_owned),
        ..Launch::default()
    };
    let bare = options(&[option("model", "plain")]);
    let both = options(&[option("model", "wise"), option("thought_level", "low")]);
    for (env, effort, told, left) in [
        (true, Some("high"), &bare, (Some("plain"), None, None)),
        (false, Some("high"), &bare, (None, Some("plain"), None)),
        (true, Some("high"), &both, (Some("wise"), None, Some("low"))),
        (false, None, &both, (None, Some("wise"), None)),
    ] {
        let mut launch = with(env, effort);
        launch.confirmed(&Category::Model, told);
        assert_eq!(picks(&launch), left);
    }
    let mut launch = with(true, None);
    launch.confirmed(&Category::ThoughtLevel, &both);
    assert_eq!(picks(&launch), (Some("smart"), None, Some("low")));
}
