use crate::call::{Call, Reply, blocking, json};
use crate::proto::{ErrorCode, RpcError, UsageParams, day_start};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: UsageParams = cx.params()?;
    if let Some(bad) = [&p.from, &p.to].into_iter().find(|d| day_start(d).is_none()) {
        let why = format!("{bad} is not a YYYY-MM-DD day");
        return Err(RpcError::new(ErrorCode::InvalidParams, why));
    }
    let store = crate::accounts::store(cx);
    json(&blocking(move || store.days(&p)).await?)
}
