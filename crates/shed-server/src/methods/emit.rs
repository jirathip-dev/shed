use crate::call::{Call, Reply, empty};
use crate::lock;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let work = {
        let mut reg = lock(cx.registry);
        reg.emit_only(cx.params()?)?
            .map(|after| (after, reg.providers.clone(), reg.path.clone()))
    };
    if let Some((after, providers, path)) = work {
        after.run(&providers, &path);
    }
    Ok(empty())
}
