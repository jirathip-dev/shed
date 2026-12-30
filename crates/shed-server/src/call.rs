use std::collections::BTreeSet;
use std::fmt::Display;
use std::io::Write as _;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use serde::de::DeserializeOwned;
pub(crate) use shed_host::call::{
    Reply, blocking, empty, internal, invalid, io_error, json, params,
};

use crate::proto::{Method, Request, RpcError};
use crate::registry::{Registry, Stream};
use crate::{Paths, Shared, handover, links, lock};

pub(crate) fn current(registry: &Mutex<Registry>) -> Result<MutexGuard<'_, Registry>, RpcError> {
    let mut reg = lock(registry);
    reg.refresh()?;
    Ok(reg)
}

pub(crate) fn tell(what: impl Display) {
    writeln!(std::io::stderr(), "shed serve: {what}").ok();
}

pub(crate) struct Call<'a> {
    pub(crate) method: Method,
    pub(crate) request: &'a Request,
    pub(crate) registry: &'a Shared,
    pub(crate) session: &'a mut Session,
}

impl<'a> Call<'a> {
    pub(crate) fn params<T: DeserializeOwned>(&self) -> Result<T, RpcError> {
        params(self.request)
    }

    pub(crate) fn reg(&self) -> Result<MutexGuard<'a, Registry>, RpcError> {
        current(self.registry)
    }

    pub(crate) async fn on_paths<T: Serialize + Send + 'static>(
        &self,
        f: impl FnOnce(&Paths) -> Result<T, RpcError> + Send + 'static,
    ) -> Reply {
        let paths = lock(self.registry).paths();
        json(&blocking(move || f(&paths)).await??)
    }
}

#[derive(Default)]
pub(crate) struct Session {
    pub(crate) protocol: Option<u32>,
    pub(crate) beats: bool,
    pub(crate) stream: Option<Stream>,
    pub(crate) watching: Option<String>,
    pub(crate) readonly: BTreeSet<String>,
    pub(crate) links: Arc<links::Links>,
    pub(crate) busy: Option<handover::Busy>,
    pub(crate) tool: Option<crate::proto::Tool>,
    pub(crate) source: String,
    pub(crate) inside: bool,
    pub(crate) link: bool,
    pub(crate) slot: Option<crate::slots::Lease>,
    pub(crate) in_line: Arc<AtomicBool>,
}
