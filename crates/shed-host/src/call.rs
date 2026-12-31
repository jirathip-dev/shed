use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::proto::{ErrorCode, Request, RpcError};

pub type Reply = Result<Value, RpcError>;

pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RpcError> {
    let joined = tokio::task::spawn_blocking(f).await;
    joined.map_err(internal)
}

pub fn params<T: DeserializeOwned>(request: &Request) -> Result<T, RpcError> {
    let empty = empty();
    let p = Some(&request.params).filter(|p| !p.is_null());
    T::deserialize(p.unwrap_or(&empty)).map_err(invalid)
}

pub fn json<T: Serialize>(value: &T) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(internal)
}

pub fn invalid(why: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, why)
}

pub fn internal(why: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::Internal, why)
}

pub fn io_error(e: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::Io, e)
}

#[must_use]
pub fn empty() -> Value {
    Value::Object(serde_json::Map::new())
}
