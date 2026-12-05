use serde_json::{Value, to_value};
use shed_proto::{Upload, UploadParams};

pub(crate) fn example() -> (Value, Value) {
    let (name, handle) = ("build".into(), "1-lint.log".to_owned());
    let (offset, data) = (4, b"ok\n".to_vec());
    let params = UploadParams {
        name,
        handle: Some(handle.clone()),
        offset,
        data,
        file: None,
    };
    (
        to_value(params).unwrap(),
        to_value(Upload { handle, size: 7 }).unwrap(),
    )
}
