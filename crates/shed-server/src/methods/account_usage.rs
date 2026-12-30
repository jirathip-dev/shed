use crate::call::{Call, Reply, blocking, invalid, json};
use crate::proto::{UsageParams, day_start};

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    let p: UsageParams = cx.params()?;
    if let Some(bad) = [&p.from, &p.to].into_iter().find(|d| day_start(d).is_none()) {
        return Err(invalid(format!("{bad} is not a YYYY-MM-DD day")));
    }
    let store = crate::accounts::store(cx);
    json(&blocking(move || store.days(&p)).await?)
}
