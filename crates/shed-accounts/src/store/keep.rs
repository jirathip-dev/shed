use shed_proto::{Provider, RpcError};

use super::{Reading, Store};

#[derive(Clone, Copy)]
pub(crate) struct Check {
    pub(crate) began: u64,
    pub(crate) last: Option<u64>,
}

impl Check {
    fn overtaken(self, checked_at: Option<u64>) -> bool {
        checked_at != self.last && checked_at > Some(self.began)
    }
}

impl Store {
    pub fn keep(&self, provider: &Provider, name: &str, reading: Reading) -> Result<(), RpcError> {
        self.kept(provider, name, reading, None)
    }

    pub(crate) fn checked(
        &self,
        provider: &Provider,
        name: &str,
        reading: Reading,
        check: Check,
    ) -> Result<(), RpcError> {
        self.kept(provider, name, reading, Some(check))
    }

    fn kept(
        &self,
        provider: &Provider,
        name: &str,
        reading: Reading,
        check: Option<Check>,
    ) -> Result<(), RpcError> {
        let key = format!("{}/{name}", provider.agent);
        self.update(|all| {
            let mut was = all.remove(&key).unwrap_or_default();
            if check.is_some_and(|c| c.overtaken(was.checked_at)) {
                all.insert(key, was);
                return;
            }
            let unauthed = was.unauthed.take();
            let unauthed = unauthed
                .filter(|u| {
                    [&was, &reading]
                        .iter()
                        .all(|r| !u.cleared(provider, r, None))
                })
                .map(|u| match check {
                    Some(c) => u.tried(c.began),
                    None => u,
                });
            all.insert(
                key,
                Reading {
                    rejected: was.rejected,
                    preferred: was.preferred,
                    spend: was.spend,
                    fell: was.fell,
                    daily: was.daily,
                    unauthed,
                    ends: was.ends,
                    ..reading
                },
            );
        })
    }
}
