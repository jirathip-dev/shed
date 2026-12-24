use shed_secrets::Store;

pub(crate) use shed_host::secrets::{refused, scoped};

use crate::call::Call;
use crate::lock;
use crate::proto::RpcError;

pub(crate) fn store(cx: &Call<'_>, scope: Option<&str>) -> Result<Store, RpcError> {
    scoped(&lock(cx.registry).path, scope)
}
