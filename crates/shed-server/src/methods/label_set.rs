use crate::call::{Call, Reply, json};
use crate::proto::LabelSetParams;

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let mut reg = cx.reg()?;
    let LabelSetParams { name, labels } = cx.params()?;
    json(&reg.set_labels(&name, &labels)?)
}
