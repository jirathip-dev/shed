use crate::manager::strayed;
use crate::service::{Checks, Row, UPDATE, old_updater, on_disk};

pub(super) fn rows(cx: &Checks<'_>) -> Vec<Row> {
    let old: Vec<String> = (old_updater(&cx.update).iter())
        .map(|file| file.display().to_string())
        .collect();
    if !old.is_empty() {
        let fix = format!("{}: an old-named updater; fix: shed install", old.join(", "));
        return vec![Row::of("update", Err(fix))];
    }
    let config = shed_server::config::update(&cx.paths.config);
    let source = match config {
        Ok(u) if !u.enabled => return vec![Row::of("update", Ok("off: [update] enabled = false".to_owned()))],
        Ok(u) => u.source,
        Err(e) => return vec![Row::of("update", Err(e))],
    };
    let update = &cx.update;
    let written = on_disk(update, &update.status());
    let written = written.and_then(|files| strayed(update).map_or(Ok(files), Err));
    let update = written.and_then(|_| match crate::update::last(cx.paths) {
        Some(why) if ["rejected", "deferred", "unreachable"].iter().any(|w| why.starts_with(w)) => {
            Err(format!("{why}; source {source}; see docs/self-update.md"))
        }
        why => Ok(format!(
            "{UPDATE}: {}; source {source}",
            why.as_deref().unwrap_or("no pass yet")
        )),
    });
    vec![Row::of("update", update)]
}
