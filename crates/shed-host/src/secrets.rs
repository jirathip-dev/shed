use std::path::Path;

use shed_secrets::{Error, Place, Store};

use crate::proto::{ErrorCode, RpcError};

fn at(state: &Path, scope: Option<&str>) -> Store {
    let files = state.with_file_name("secrets");
    Store::open(Place {
        service: "shed-secret".into(),
        prefix: scope.map(|s| format!("{s}/")).unwrap_or_default(),
        files: scope.map_or_else(|| files.clone(), |s| files.join(s)),
    })
}

pub fn scoped(state: &Path, scope: Option<&str>) -> Result<Store, RpcError> {
    let named = |s: &str| s.split('/').all(crate::agents::safe);
    match scope {
        Some(s) if !named(s) => Err(RpcError::new(
            ErrorCode::InvalidParams,
            format!("{s:?} is not a scope: names of A-Z, a-z, 0-9, '.', '_' and '-' joined by '/'"),
        )),
        _ => Ok(at(state, scope)),
    }
}

#[must_use]
pub fn refused(e: Error) -> RpcError {
    let code = match e {
        Error::Name(_) | Error::Size => ErrorCode::InvalidParams,
        _ => ErrorCode::SecretStore,
    };
    RpcError::new(code, e)
}

/// What stops the store beside state file `state`, each with whether it fails a read or save of every secret.
#[must_use]
pub fn problems(state: &Path) -> Vec<(bool, String)> {
    let all = at(state, None).problems().into_iter();
    all.map(|e| (!matches!(e, Error::Unsigned), e.to_string()))
        .collect()
}
