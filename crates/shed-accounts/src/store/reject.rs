use shed_core::clock;
use shed_proto::{Account, Provider, RpcError};

use super::reading::hold;
use super::{Reading, Store, key_of};
use crate::token::{self, Token};

impl Reading {
    pub(super) fn rekeyed(&mut self, provider: &Provider, same: bool) {
        self.rejected = None;
        if !same && provider.balance.is_some() {
            self.balance = None;
            self.checked_at = None;
            self.unanswered = None;
            self.unauthed = None;
        }
    }
}

pub(crate) enum Setup {
    None,
    Refused,
    Live(Token),
}

pub(crate) struct Opened {
    pub(crate) id: Option<String>,
    pub(crate) signed_in: bool,
    pub(crate) account: Account,
    pub(crate) token: Result<Setup, RpcError>,
}

impl Store {
    pub(super) fn holds(&self, provider: &Provider, name: &str, token: &Token) -> bool {
        Token::read(&self.token_file(provider, name)).is_ok_and(|now| now.same(token))
    }

    fn token(&self, provider: &Provider, name: &str, now: &Reading) -> Result<Setup, RpcError> {
        let file = self.token_file(provider, name);
        match token::info(&file, None) {
            None => Ok(Setup::None),
            Some(saved) if now.rejected == Some(saved.saved_at) => Ok(Setup::Refused),
            Some(_) => Token::read(&file).map(Setup::Live),
        }
    }

    pub(crate) fn setup(
        &self,
        provider: &Provider,
        name: &str,
    ) -> Result<(Option<String>, Setup), RpcError> {
        let _held = hold();
        self.folder(provider, name)?;
        let now = self.known(provider, name)?;
        let token = self.token(provider, name, &now)?;
        Ok((now.id, token))
    }

    pub(crate) fn opened(&self, provider: &Provider, name: &str) -> Result<Opened, RpcError> {
        let _held = hold();
        let now = self.known(provider, name)?;
        let token = self.token(provider, name, &now);
        let account = self.account_with(provider, name, clock::unix_now(), now.clone())?;
        Ok(Opened {
            id: now.id,
            signed_in: now.signed_in,
            account,
            token,
        })
    }

    pub(crate) fn refuse(&self, provider: &Provider, name: &str, reading: &mut Reading) -> bool {
        let Some(now) = token::info(&self.token_file(provider, name), None) else {
            return false;
        };
        reading.rejected.replace(now.saved_at) != Some(now.saved_at)
    }

    /// Marks `token` refused by its upstream, while the account is still the one with `id` and holds that token; true the first time.
    pub fn reject(
        &self,
        provider: &Provider,
        name: &str,
        id: Option<&str>,
        token: &Token,
    ) -> Result<bool, RpcError> {
        let mut fresh = false;
        self.update(|all| {
            if !self.holds(provider, name, token) || !self.is_still(all, provider, name, id) {
                return;
            }
            fresh = self.refuse(
                provider,
                name,
                all.entry(key_of(provider, name)).or_default(),
            );
        })?;
        Ok(fresh)
    }
}

#[cfg(test)]
mod tests {
    use crate::store::Store;
    use crate::store::tests::{add, provider, remove, temp};
    use crate::token::Token;

    #[test]
    fn a_refusal_marks_only_the_account_and_the_token_it_was_of() {
        let dir = temp("store-reject");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let (old, new) = (Token::from_raw("old".into()), Token::from_raw("new".into()));
        let id = || store.reading(&p, "a").id;
        let marked = || store.reading(&p, "a").rejected.is_some();
        let save = |token| store.save_token(&p, "a", id().as_deref(), token);
        store.add(&p, &add("a", None)).expect("added");
        save(&old).expect("saved");
        let first = id();
        remove(&store, &p, "a").expect("removed");
        store.add(&p, &add("a", None)).expect("added again");
        save(&old).expect("the same key");
        for stale in [first.as_deref(), None] {
            assert!(!store.reject(&p, "a", stale, &old).expect("late"));
            assert!(!marked(), "{stale:?} is another account's");
        }
        save(&new).expect("a new key");
        assert!(!store.reject(&p, "a", id().as_deref(), &old).expect("late"));
        assert!(!marked(), "the refusal was of the key before");
        assert!(store.reject(&p, "a", id().as_deref(), &new).expect("ours"));
        assert!(marked());
        assert!(!store.reject(&p, "a", id().as_deref(), &new).expect("known"));
    }

    #[test]
    fn a_token_saved_in_the_second_of_a_refusal_is_not_refused_until_it_is_itself() {
        let dir = temp("store-rekeyed");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let (old, new) = (Token::from_raw("old".into()), Token::from_raw("new".into()));
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let file = store.token_file(&p, "a");
        let save = |token| {
            let saved = store.save_token(&p, "a", id.as_deref(), token);
            saved.expect("saved");
            let file = std::fs::File::options().write(true).open(&file);
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000);
            file.and_then(|f| f.set_modified(at)).expect("one second");
        };
        let refused = || store.account(&p, "a").expect("a").token.map(|t| t.rejected);
        save(&old);
        assert!(store.reject(&p, "a", id.as_deref(), &old).expect("ours"));
        assert_eq!(refused(), Some(true));
        save(&new);
        assert_eq!(refused(), Some(false), "it took the old one's refusal");
        assert!(store.reject(&p, "a", id.as_deref(), &new).expect("ours"));
        assert_eq!(refused(), Some(true));
    }

    #[test]
    fn a_token_that_cannot_be_saved_leaves_the_refusal_of_the_one_there() {
        let dir = temp("store-rekey-fails");
        let store = Store::beside(&dir.path().join("state.json"));
        let p = provider();
        let (old, new) = (Token::from_raw("old".into()), Token::from_raw("new".into()));
        store.add(&p, &add("a", None)).expect("added");
        let id = store.reading(&p, "a").id;
        let save = |token| store.save_token(&p, "a", id.as_deref(), token);
        save(&old).expect("saved");
        assert!(store.reject(&p, "a", id.as_deref(), &old).expect("ours"));
        let blocked = store.token_file(&p, "a").with_extension("new");
        std::fs::create_dir(&blocked).expect("a write that fails");
        save(&new).expect_err("no token saved");
        let token = store.account(&p, "a").expect("a").token;
        assert!(token.is_some_and(|t| t.rejected), "the old key is back");
    }
}
