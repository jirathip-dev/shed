use crate::call::{Call, Reply};
use crate::tools::registry;

pub(super) async fn call(cx: &mut Call<'_>) -> Reply {
    cx.on_paths(|paths| registry::list(&paths.state)).await
}
