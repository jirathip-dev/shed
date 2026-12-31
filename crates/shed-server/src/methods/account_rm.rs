use crate::call::{Call, Reply, blocking, empty, tell};
use crate::proto::{AccountName, ErrorCode, RpcError};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let AccountName { provider, name, .. } = cx.params()?;
    let (store, record) = crate::accounts::open(cx, &provider).await?;
    let _alone = crate::accounts::alone(&provider, &name).await;
    if let Some(login) = crate::accounts::login_running(&*cx.reg()?, &provider, &name) {
        return Err(RpcError::new(ErrorCode::StillRunning, format!("its login {login} runs")));
    }
    let (folder, id) = store.whose(&record, &name)?;
    if name != shed_accounts::store::DEFAULT {
        shed_accounts::check::logout(&record, folder.as_deref()).await;
    }
    for left in blocking(move || store.remove(&record, &name, id.as_deref())).await?? {
        let left = left.display();
        tell(format_args!("{left} of a removed account is not deleted yet"));
    }
    Ok(empty())
}
