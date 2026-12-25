use super::super::form::read;
use super::*;

fn asks(id: u32, message: &str) -> Step {
    let params = json!({"mode": "form", "sessionId": "s", "message": message,
        "requestedSchema": {"type": "object", "properties": {}}});
    Step::Send(json!({"id": id, "method": "elicitation/create", "params": params}))
}

fn takes_back(id: u32) -> Step {
    Step::Send(json!({"method": "$/cancel_request", "params": {"requestId": id}}))
}

#[tokio::test(start_paused = true)]
async fn a_form_waits_for_a_person_and_never_times_out() {
    let steps = vec![asks(7, "Which one?\nPick.")];
    let (reports, slept) = reports(steps, None, fake("x")).await;
    let last = reports.last().unwrap();
    assert_eq!(
        (last.state.as_str(), last.note.as_deref()),
        ("blocked", Some("Which one?"))
    );
    assert_eq!(last.kind.as_deref(), Some("question"));
    assert_eq!(slept, None);
}

#[tokio::test(start_paused = true)]
async fn a_withdrawn_form_shows_the_one_still_open_then_the_approval_under_it() {
    let steps = vec![
        Step::Ask("rm notes"),
        asks(7, "First?"),
        asks(8, "Second?"),
        Step::Wait(1),
        takes_back(8),
        takes_back(7),
    ];
    let (states, slept) = lane(steps, None, fake("x")).await;
    let approval = || st("waiting-approval", Some("rm notes"));
    let first = || st("blocked", Some("First?"));
    let second = st("blocked", Some("Second?"));
    let want = [
        st("working", None),
        approval(),
        first(),
        second,
        first(),
        approval(),
    ];
    assert_eq!(states, want);
    assert_eq!(slept, None);
}

#[tokio::test(start_paused = true)]
async fn an_approval_that_comes_under_an_open_form_shows_once_the_form_closes() {
    let steps = vec![
        asks(7, "First?"),
        Step::Ask("rm notes"),
        Step::Wait(1),
        takes_back(7),
    ];
    let (states, slept) = lane(steps, None, fake("x")).await;
    let want = [
        st("working", None),
        st("blocked", Some("First?")),
        st("blocked", Some("First?")),
        st("waiting-approval", Some("rm notes")),
    ];
    assert_eq!(states, want);
    assert_eq!(slept, None);
}

#[test]
fn a_form_keeps_the_agents_field_order_and_an_unknown_type_its_own_schema() {
    let odd = json!({"type": "date-range", "title": "When"});
    let nested = json!({"type": "array", "items": {"type": "object"}});
    let form = json!({"message": "m", "requestedSchema": {"required": ["z"], "properties": {
        "z": {"type": "string", "enum": ["x", "y"], "default": "x"},
        "a": {"type": "array", "minItems": 1, "items": {"anyOf": [
            {"const": "p", "title": "P", "description": "the p"}]}},
        "m": {"type": "string", "maxLength": 9, "format": "email"},
        "odd": odd, "nested": nested}}});
    let question = read("q1".to_owned(), &form).unwrap();
    let kinds = question.fields.iter().map(|f| (f.id.as_str(), &*f.kind));
    let want = [
        ("z", "choice"),
        ("a", "choices"),
        ("m", "text"),
        ("odd", "date-range"),
        ("nested", "array"),
    ];
    assert_eq!(kinds.collect::<Vec<_>>(), want);
    let [z, a, m, odd_field, nested_field] = &question.fields[..] else {
        panic!("five fields");
    };
    assert!(z.required && !a.required);
    assert_eq!(z.default, Some(json!("x")));
    assert_eq!(z.options[1].title, "y");
    assert_eq!(a.options[0].description.as_deref(), Some("the p"));
    assert_eq!((&a.min, &m.max), (&Some(1.into()), &Some(9.into())));
    assert_eq!(m.format.as_deref(), Some("email"));
    assert_eq!(
        (&odd_field.schema, &nested_field.schema),
        (&Some(odd), &Some(nested))
    );
    assert_eq!(z.schema, None);
}

#[test]
fn what_is_not_a_form_is_refused_with_its_reason() {
    for (params, why) in [
        (
            json!({"mode": "url", "message": "m", "url": "https://x.test"}),
            "shed takes only forms, not the mode \"url\"",
        ),
        (json!({"requestedSchema": {}}), "the form has no message"),
        (json!({"message": "m"}), "the form has no requestedSchema"),
        (
            json!({"message": "m", "requestedSchema": {"properties": []}}),
            "the form's properties are not an object",
        ),
    ] {
        assert_eq!(read("q1".to_owned(), &params).unwrap_err(), why);
    }
}
