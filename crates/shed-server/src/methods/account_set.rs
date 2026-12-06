use crate::call::{Call, Reply, blocking, json};
use crate::proto::AccountSet;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let AccountSet {
        provider,
        name,
        ends,
        ..
    } = cx.params()?;
    let (store, record) = crate::accounts::open(cx, &provider).await?;
    let id = record.id.clone();
    let set = move || {
        store.set_ends(&record, &name, ends.as_deref())?;
        store.account(&record, &name)
    };
    let account = blocking(set).await??;
    json(&crate::accounts::shown(&*cx.reg()?, &id, account))
}
