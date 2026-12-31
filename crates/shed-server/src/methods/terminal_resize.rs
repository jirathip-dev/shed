use crate::call::{Call, Reply, empty, invalid};
use crate::proto::{ResizeParams, TerminalResizeParams};

pub(super) fn call(cx: &mut Call<'_>) -> Reply {
    let reg = cx.reg()?;
    let p: TerminalResizeParams = cx.params()?;
    let Some(name) = p.terminal.or_else(|| cx.session.watching.clone()) else {
        return Err(invalid("give terminal, or watch one first"));
    };
    let (rows, cols) = (p.rows, p.cols);
    reg.resize(&ResizeParams { name, rows, cols })
        .map(|()| empty())
}
