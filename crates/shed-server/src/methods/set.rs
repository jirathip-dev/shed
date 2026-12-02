use crate::call::{Call, Reply, json};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let (applied, input) = cx.reg()?.set(cx.params()?)?;
    if let Some(input) = input {
        input.write().await?;
    }
    json(&applied)
}
