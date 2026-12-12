use crate::call::{Call, Reply, blocking, empty};
use crate::proto::{Change, SecretName};
use crate::secrets::{refused, store};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let SecretName { name, scope } = cx.params()?;
    let store = store(cx, scope.as_deref())?;
    let removed = name.clone();
    blocking(move || store.remove(&removed)).await?.map_err(refused)?;
    cx.session.links.changes.send(&Change::SecretRemoved { name });
    Ok(empty())
}
