use crate::call::{Call, Reply, blocking, json};
use crate::proto::{AccountMoves, AccountUse};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let AccountUse { provider, name, .. } = cx.params()?;
    let (store, record) = crate::accounts::open(cx, &provider).await?;
    let Some(name) = name else {
        blocking(move || store.prefer(&record, None)).await??;
        return json(&AccountMoves::default());
    };
    let account = store.account(&record, &name)?;
    let account = crate::accounts::shown(&*cx.reg()?, &record.id, account);
    shed_accounts::choice::usable(&account)?;
    store.prefer(&record, Some(&name))?;
    let inputs = cx.reg()?.use_account(&record, &name);
    json(&crate::accounts::moves(inputs).await)
}
