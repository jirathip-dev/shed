use crate::flows::Driven;
use crate::registry::{Entry, Registry};
use shed_proto::flow::terminal::{Action, Fact, Terminal as Table};
use shed_proto::{ErrorCode, RpcError, RunParams, TerminalInfo};

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Registry {
    pub(super) fn parent(&self, p: &mut RunParams) -> Result<(), RpcError> {
        if let Some(parent) = &mut p.parent {
            parent.name = self.named(&parent.name);
        }
        if let Some(parent) = p.parent.as_ref().map(|p| &p.name) {
            let gone = |_| {
                RpcError::new(
                    ErrorCode::NoSuchTerminal,
                    format!("parent {parent} is not running"),
                )
            };
            self.live(parent).map_err(gone)?;
        }
        Ok(())
    }

    pub(super) fn new_name(
        &mut self,
        name: Option<String>,
        replace: bool,
    ) -> Result<(String, Option<Driven<Table>>), RpcError> {
        match name {
            Some(name) if !valid_name(&name) => Err(RpcError::new(
                ErrorCode::InvalidParams,
                "name must match [A-Za-z0-9._-]+",
            )),
            Some(name) if self.entries.contains_key(&name) => {
                let fact = if replace { Fact::Replace } else { Fact::Run };
                if self.fact(&name, fact)? != Some(Action::Restart) {
                    return Err(RpcError::new(ErrorCode::NameTaken, name));
                }
                let (_, flow, clear) = self
                    .clear(&name)
                    .ok_or_else(|| RpcError::new(ErrorCode::NameTaken, &name))?;
                clear();
                Ok((name, Some(flow)))
            }
            Some(name) => Ok((name, None)),
            None => Ok((
                (1..=self.entries.len() + 1)
                    .map(|n| format!("t{n}"))
                    .find(|n| !self.entries.contains_key(n))
                    .unwrap_or_default(),
                None,
            )),
        }
    }

    pub(super) fn same_run(&self, p: &RunParams) -> Option<TerminalInfo> {
        let id = p.id.as_ref()?;
        let named = |e: &&Entry| p.name.as_ref().is_none_or(|n| *n == e.info.name);
        let entry = self
            .entries
            .values()
            .filter(named)
            .find(|e| e.info.id == *id)?;
        Some(entry.view())
    }
}

#[cfg(kani)]
mod laws {
    use super::valid_name;

    #[kani::proof]
    #[kani::unwind(6)]
    fn valid_terminal_name_is_non_empty_and_ascii_safe() {
        assert!(!valid_name(""));
        let raw: [u8; 3] = kani::any();
        let len: usize = kani::any_where(|n| *n <= 3);
        let Ok(name) = std::str::from_utf8(&raw[..len]) else {
            return;
        };
        let expected = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        assert_eq!(valid_name(name), expected);
        if valid_name(name) {
            assert!(!name.is_empty());
            assert!(name.bytes().all(|b| {
                b.is_ascii()
                    && b != b'/'
                    && b != b'\\'
                    && b != 0
                    && !b.is_ascii_whitespace()
                    && !b.is_ascii_control()
            }));
        }
    }
}
