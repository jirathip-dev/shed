use std::path::Path;

use shed_proto::{Provider, Usage};

use super::{command, run};

const WHY: &str = "usage:";

pub(super) async fn usage(
    provider: &Provider,
    folder: Option<&Path>,
    now: u64,
) -> Option<Result<Usage, String>> {
    let probe = provider.usage.as_ref()?;
    let ran = run(&command(
        provider,
        folder,
        &probe.command,
        &probe.env,
        &probe.unset,
    ))
    .await;
    let out = match ran {
        Ok((_, out, _)) => out,
        Err(e) => return Some(Err(format!("{WHY} {e}"))),
    };
    Some(provider.read_usage(&out, now).ok_or_else(|| {
        let why = out.lines().map(str::trim).find(|l| l.starts_with(WHY));
        why.unwrap_or("usage: not read").to_owned()
    }))
}

pub(super) fn with_why(line: &str, why: Option<&str>) -> String {
    let line = line.split(" · usage:").next().unwrap_or(line);
    why.map_or_else(|| line.to_owned(), |w| format!("{line} · {w}"))
}

fn window_rank(id: &str) -> (u8, &str) {
    let rank = match id {
        "5h" => 0,
        "7d" => 1,
        _ if id.starts_with("7d-") => 2,
        "30d" => 3,
        _ => 4,
    };
    (rank, id)
}

/// Merge a fresh usage reading over a prior one, keeping unexpired reset times on matching windows.
#[must_use]
pub fn merge_usage(old: Option<Usage>, mut now: Usage) -> Usage {
    let Some(prev) = old else {
        return now;
    };
    for window in &mut now.windows {
        if window.resets_at.is_none() {
            window.resets_at = prev
                .windows
                .iter()
                .find(|w| w.id == window.id)
                .and_then(|w| w.resets_at)
                .filter(|&t| t > now.read_at);
        }
    }
    if now.extra.is_none() {
        now.extra = prev.extra;
    }
    now
}

/// Merge an incremental quota event over a prior usage reading, keeping unexpired companion windows.
#[must_use]
pub fn merge_quota(old: Option<Usage>, now: Usage) -> Usage {
    let prev = old.clone();
    let mut merged = merge_usage(old, now);
    if let Some(prev) = prev {
        for window in prev.windows {
            let reported = merged.windows.iter().any(|w| w.id == window.id);
            let active = window.resets_at.is_none_or(|t| t > merged.read_at);
            if !reported && active {
                merged.windows.push(window);
            }
        }
    }
    merged
        .windows
        .sort_by(|a, b| window_rank(&a.id).cmp(&window_rank(&b.id)));
    merged
}

#[cfg(test)]
mod tests {
    use shed_proto::{Usage, Window};

    use super::{merge_quota, merge_usage};

    #[test]
    fn merge_usage_preserves_future_resets_and_drops_expired_or_removed_windows() {
        let old = Usage {
            windows: vec![
                Window {
                    id: "5h".into(),
                    used_pct: 40,
                    resets_at: Some(2000),
                },
                Window {
                    id: "7d".into(),
                    used_pct: 80,
                    resets_at: Some(1200),
                },
                Window {
                    id: "30d".into(),
                    used_pct: 10,
                    resets_at: Some(9000),
                },
            ],
            read_at: 1000,
            extra: Some(true),
        };
        let next = Usage {
            windows: vec![
                Window {
                    id: "5h".into(),
                    used_pct: 55,
                    resets_at: None,
                },
                Window {
                    id: "7d".into(),
                    used_pct: 15,
                    resets_at: None,
                },
            ],
            read_at: 1500,
            extra: None,
        };
        let merged = merge_usage(Some(old), next);
        assert_eq!(merged.windows.len(), 2);
        assert_eq!(merged.windows[0].id, "5h");
        assert_eq!(merged.windows[0].used_pct, 55);
        assert_eq!(merged.windows[0].resets_at, Some(2000));
        assert_eq!(merged.windows[1].id, "7d");
        assert_eq!(merged.windows[1].used_pct, 15);
        assert_eq!(merged.windows[1].resets_at, None);
        assert_eq!(merged.extra, Some(true));
    }

    #[test]
    fn merge_quota_keeps_unexpired_companion_windows_and_drops_expired_ones() {
        let old = Usage {
            windows: vec![
                Window {
                    id: "5h".into(),
                    used_pct: 35,
                    resets_at: Some(3000),
                },
                Window {
                    id: "7d".into(),
                    used_pct: 70,
                    resets_at: Some(9000),
                },
                Window {
                    id: "30d".into(),
                    used_pct: 10,
                    resets_at: Some(1500),
                },
            ],
            read_at: 1000,
            extra: Some(false),
        };
        let next = Usage {
            windows: vec![Window {
                id: "7d".into(),
                used_pct: 75,
                resets_at: Some(9000),
            }],
            read_at: 2000,
            extra: None,
        };
        let merged = merge_quota(Some(old), next);
        assert_eq!(
            merged.windows,
            vec![
                Window {
                    id: "5h".into(),
                    used_pct: 35,
                    resets_at: Some(3000),
                },
                Window {
                    id: "7d".into(),
                    used_pct: 75,
                    resets_at: Some(9000),
                },
            ]
        );
        assert_eq!(merged.extra, Some(false));
    }

    #[test]
    fn bug_740_with_why_replaces_suffix_and_window_rank_orders_all_buckets() {
        assert_eq!(super::with_why("signed in", None), "signed in");
        assert_eq!(super::with_why("signed in · usage: old", None), "signed in");
        assert_eq!(
            super::with_why("signed in · usage: old", Some("usage: PERMISSION_DENIED")),
            "signed in · usage: PERMISSION_DENIED"
        );
        assert_eq!(
            super::with_why("signed in", Some("usage: not read")),
            "signed in · usage: not read"
        );

        let win = |id: &str| Window {
            id: id.into(),
            used_pct: 10,
            resets_at: Some(9000),
        };
        let old = Usage {
            windows: vec![win("10d"), win("30d"), win("7d-sonnet"), win("7d")],
            read_at: 1000,
            extra: None,
        };
        let next = Usage {
            windows: vec![win("7d-opus"), win("5h")],
            read_at: 2000,
            extra: None,
        };
        let merged = merge_quota(Some(old), next);
        let ids: Vec<&str> = merged.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["5h", "7d", "7d-opus", "7d-sonnet", "30d", "10d"]);
    }

    #[test]
    fn bug_817_merge_usage_and_quota_expire_windows_at_exact_read_at_boundary() {
        let old = Usage {
            windows: vec![
                Window {
                    id: "5h".into(),
                    used_pct: 50,
                    resets_at: Some(2000),
                },
                Window {
                    id: "7d".into(),
                    used_pct: 60,
                    resets_at: Some(2000),
                },
                Window {
                    id: "30d".into(),
                    used_pct: 70,
                    resets_at: Some(2001),
                },
            ],
            read_at: 1000,
            extra: None,
        };
        let next = Usage {
            windows: vec![Window {
                id: "5h".into(),
                used_pct: 20,
                resets_at: None,
            }],
            read_at: 2000,
            extra: None,
        };
        let merged_usage = merge_usage(Some(old.clone()), next.clone());
        assert_eq!(merged_usage.windows[0].resets_at, None);

        let merged_quota = merge_quota(Some(old), next);
        let ids: Vec<&str> = merged_quota.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["5h", "30d"]);
    }
}
