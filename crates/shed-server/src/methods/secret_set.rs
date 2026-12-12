use shed_secrets::Secret;

use crate::call::{Call, Reply, blocking, empty};
use crate::proto::{Change, SecretSet};
use crate::secrets::{refused, store};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let SecretSet { name, value, scope } = cx.params()?;
    let value = Secret::new(value).map_err(refused)?;
    let store = store(cx, scope.as_deref())?;
    let saved = name.clone();
    blocking(move || store.set(&saved, &value)).await?.map_err(refused)?;
    cx.session.links.changes.send(&Change::SecretSet { name });
    Ok(empty())
}
