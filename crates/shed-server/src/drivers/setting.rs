use shed_proto::{DriverKind, Policy, Provider, Setting};

pub(crate) fn word(policy: Policy) -> &'static str {
    match policy {
        Policy::Allow => "allow",
        Policy::Deny => "deny",
        Policy::Ask => "ask",
        Policy::Judge => "judge",
    }
}

pub(crate) fn relaunch(
    cmd: &[String],
    record: &Provider,
    stream: bool,
    (was, to): (&Setting, &Setting),
) -> Result<Vec<String>, String> {
    let mut cmd = cmd.to_vec();
    if let Some(effort) = &to.effort {
        let kind = if stream {
            DriverKind::Stream
        } else {
            DriverKind::Acp
        };
        let old = record.pick(kind, None, was.effort.as_deref())?.args;
        let new = record.pick(kind, None, Some(effort))?.args;
        if new.is_empty() {
            return Err(format!(
                "{} takes no effort {effort} at its start",
                record.id
            ));
        }
        let at = (cmd.len().checked_sub(old.len()))
            .filter(|&at| cmd.get(at..) == Some(old.as_slice()))
            .ok_or("the agent's command does not end with its effort's arguments")?;
        cmd.truncate(at);
        cmd.extend(new);
    }
    if let (Some(policy), true) = (to.policy, stream) {
        let stream = record.stream.clone().unwrap_or_default();
        let flags = |p: Policy| {
            let none = || format!("policy {} has no flags on the stream driver", word(p));
            stream.policy.get(word(p)).cloned().ok_or_else(none)
        };
        let old = [
            stream.command.clone(),
            flags(was.policy.unwrap_or_default())?,
        ]
        .concat();
        let at = (cmd.windows(old.len().max(1)).position(|w| w == old))
            .ok_or("the agent's command has no policy flags to change")?;
        let from = at.saturating_add(stream.command.len());
        cmd.splice(from..at.saturating_add(old.len()), flags(policy)?);
    }
    Ok(cmd)
}
