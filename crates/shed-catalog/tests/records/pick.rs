use shed_catalog::Catalog;
use shed_proto::{DriverKind, Picked};

use crate::{owned, words};

#[test]
fn pick_places_a_model_and_an_effort_for_the_driver_that_runs() {
    let catalog = Catalog::built_in();
    let claude = catalog.by_id("claude-acp").cloned().unwrap_or_default();
    let acp = claude.pick(DriverKind::Acp, Some("opus"), Some("max"));
    let want = Picked {
        env: owned(&[("ANTHROPIC_MODEL", "opus")]),
        args: words(&["--effort", "max"]),
    };
    assert_eq!(acp, Ok(want));
    let stream = claude.pick(DriverKind::Stream, Some("opus"), Some("low"));
    let want = Picked {
        env: Vec::new(),
        args: words(&["--model", "opus", "--effort", "low"]),
    };
    assert_eq!(stream, Ok(want));
    assert_eq!(
        claude.pick(DriverKind::Acp, None, None),
        Ok(Picked::default())
    );
    let wrong = claude.pick(DriverKind::Acp, None, Some("huge"));
    assert_eq!(
        wrong,
        Err("claude-acp takes no effort huge on this driver".to_owned())
    );
    let gemini = catalog.by_id("gemini").cloned().unwrap_or_default();
    let model = gemini
        .pick(DriverKind::Acp, Some("flash"), None)
        .map(|p| p.env);
    assert_eq!(model, Ok(owned(&[("GEMINI_MODEL", "flash")])));
    assert!(gemini.pick(DriverKind::Acp, None, Some("low")).is_err());
    let codex = catalog.by_id("codex-acp").cloned().unwrap_or_default();
    assert!(codex.pick(DriverKind::Acp, Some("any"), None).is_err());
}

#[test]
fn claude_names_four_models_and_antigravity_takes_its_model_from_a_variable() {
    assert_eq!(crate::record("claude").models.len(), 4);
    let agy = crate::record("antigravity-acp");
    assert_eq!(agy.model_env.as_deref(), Some("AGY_ACP_DEFAULT_MODEL"));
}
