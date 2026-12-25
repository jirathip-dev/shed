use crate::call::{Call, Reply, empty};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let input = cx.reg()?.send(cx.params()?)?;
    input.write(cx.registry).await?;
    Ok(empty())
}
