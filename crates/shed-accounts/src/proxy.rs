use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use shed_core::runner::{self, Piped};
use shed_proto::{Provider, ProxyKey, ProxyMode, ProxyRecord};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader,
};
use tokio::net::{UnixListener, UnixStream};

use crate::cloud_code::{self, Reply, Translation};
use crate::keys::{Keys, random_hex};
use crate::oauth::{self, Login, Logins, ResolvedAuth};
use crate::signers::Signers;
use crate::store::Store;
use crate::token::Token;

const DROP: &str = "host connection content-length transfer-encoding keep-alive x-api-key authorization accept-encoding expect";

fn dropped(name: &str, extra: &[String]) -> bool {
    let trimmed = name.trim();
    DROP.split_whitespace()
        .any(|d| d.eq_ignore_ascii_case(trimmed))
        || extra.iter().any(|d| d.eq_ignore_ascii_case(trimmed))
}

const MAX_BODY: usize = 64 << 20;

/// The provider records the proxy signs for, by their `agent` name.
pub type Records = Box<dyn Fn(&str) -> Option<Provider> + Send + Sync>;

/// Told that the upstream keeps answering a key's model calls (its POSTs) with 429, and why, or with `None` as soon as it accepts one.
pub type Refusals = Box<dyn Fn(&ProxyKey, Option<&str>) + Send + Sync>;

/// What the proxy answers a request that has no live key with.
pub const NO_KEY: &str = "unknown, revoked or ended key";

const REFUSED: &str = "429";
const NO_RETRY: &str = "x-should-retry: false\r\n";
const KEEPS: u32 = 3;
const MAX_REFUSAL: u64 = 1 << 20;

fn refusal(status: &str, body: &[u8]) -> String {
    let said = serde_json::from_slice::<serde_json::Value>(body).unwrap_or_default();
    let error = said.pointer("/0/error").or_else(|| said.get("error"));
    let text = |key| error.and_then(|e| e.get(key)?.as_str());
    let kind = text("status").or_else(|| text("type"));
    let words = [Some(status), kind, text("message")];
    let words = words.into_iter().flatten().flat_map(str::split_whitespace);
    let line = words.collect::<Vec<_>>().join(" ");
    line.chars().take(300).collect()
}

/// The proxy's keys, accounts and records.
pub struct Proxy {
    refused: Mutex<BTreeMap<String, u32>>,
    refusals: Refusals,
    keys: Keys,
    signers: Signers,
    store: Store,
    scratch: PathBuf,
    home: PathBuf,
    records: Records,
    logins: Logins,
}

struct Request {
    method: String,
    path: String,
    heads: Vec<(String, String)>,
    body: Vec<u8>,
}

enum ReadError {
    Io(io::Error),
    Refuse(Refusal),
}

impl From<io::Error> for ReadError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<Refusal> for ReadError {
    fn from(refusal: Refusal) -> Self {
        Self::Refuse(refusal)
    }
}

struct TempBody(PathBuf);

impl TempBody {
    fn of(folder: &Path, bytes: &[u8]) -> Result<Self, RelayError> {
        let hex = random_hex(8).map_err(before)?;
        let path = folder.join(format!("{hex}.body"));
        let mut made = DirBuilder::new();
        made.recursive(true).mode(0o700);
        made.create(folder).map_err(before)?;
        write_ephemeral_private(&path, bytes).map_err(before)?;
        Ok(Self(path))
    }
}

impl Drop for TempBody {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

fn write_ephemeral_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)
}

impl Request {
    fn head(&self, name: &str) -> Option<&str> {
        self.heads
            .iter()
            .find(|h| h.0 == name)
            .map(|h| h.1.as_str())
    }
}

type Refusal = (u16, String);

pub(crate) fn quoted(v: &str) -> String {
    v.replace('\\', "\\\\").replace('"', "\\\"")
}

pub(crate) async fn curl(args: &[&str], conf: String) -> Result<Piped, (&'static str, io::Error)> {
    let none = BTreeMap::new();
    let mut child =
        runner::piped("curl", args, Path::new("/"), (&[], &none)).map_err(|e| ("", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let sent = stdin.write_all(conf.as_bytes()).await;
        sent.map_err(|e| (" stdin", e))?;
    }
    drop(conf);
    Ok(child)
}

fn safe(path: &str, proxy: &ProxyRecord) -> bool {
    let hostile = path.chars().any(|c| "@\\#\"".contains(c) || c.is_control());
    let dots = (path.split(['?', '/']))
        .map(|seg| seg.to_ascii_lowercase().replace("%2e", "."))
        .any(|seg| seg == "." || seg == "..");
    !hostile && !dots && proxy.paths.iter().any(|p| path.starts_with(p.as_str()))
}

fn extract_secret(req: &Request) -> Option<String> {
    let bearer = req.head("authorization").and_then(|a| {
        a.strip_prefix("Bearer ")
            .or_else(|| a.strip_prefix("bearer "))
    });
    let mut heads = [req.head("x-api-key"), bearer].into_iter().flatten();
    let in_json = || {
        let body = serde_json::from_slice::<serde_json::Value>(&req.body).ok()?;
        oauth::extract_proxy_key(body.get("refresh_token")?.as_str()?)
    };
    let in_form = || {
        let mut pairs = std::str::from_utf8(&req.body).ok()?.split('&');
        pairs.find_map(|p| oauth::extract_proxy_key(p.strip_prefix("refresh_token=")?))
    };
    (heads.find_map(oauth::extract_proxy_key))
        .or_else(in_json)
        .or_else(in_form)
}

fn fits(length: usize) -> Result<(), Refusal> {
    if length > MAX_BODY {
        return Err((413, "request body exceeds 64 MiB limit".to_owned()));
    }
    Ok(())
}

async fn read_chunked(
    stream: &mut BufReader<UnixStream>,
    line: &mut String,
) -> Result<Vec<u8>, ReadError> {
    let mut body = Vec::new();
    loop {
        line.clear();
        if stream.read_line(line).await? == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        let hex = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(hex, 16)
            .map_err(|_| (400, "invalid chunked encoding".to_owned()))?;
        if size == 0 {
            loop {
                line.clear();
                if stream.read_line(line).await? == 0 || line.trim().is_empty() {
                    break;
                }
            }
            return Ok(body);
        }
        fits(body.len().saturating_add(size))?;
        let start = body.len();
        body.resize(start + size, 0);
        if let Some(slot) = body.get_mut(start..start + size) {
            stream.read_exact(slot).await?;
        }
        let mut crlf = [0u8; 2];
        stream.read_exact(&mut crlf).await?;
    }
}

async fn read(stream: &mut BufReader<UnixStream>) -> Result<Request, ReadError> {
    let mut line = String::new();
    stream.read_line(&mut line).await?;
    let mut words = line.split_whitespace().map(str::to_owned);
    let (method, path) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let mut heads = Vec::new();
    loop {
        line.clear();
        if stream.read_line(&mut line).await? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            heads.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }
    }
    let chunked = heads
        .iter()
        .any(|h| h.0 == "transfer-encoding" && h.1.to_ascii_lowercase().contains("chunked"));
    let body = if chunked {
        read_chunked(stream, &mut line).await?
    } else {
        let length = heads
            .iter()
            .find(|h| h.0 == "content-length")
            .and_then(|h| h.1.parse::<usize>().ok())
            .unwrap_or(0);
        fits(length)?;
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await?;
        body
    };
    Ok(Request {
        method,
        path,
        heads,
        body,
    })
}

async fn write_answer(
    out: &mut UnixStream,
    (status, more): (&str, &str),
    body: &[u8],
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\n{more}content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    out.write_all(head.as_bytes()).await?;
    out.write_all(body).await
}

async fn refuse(out: &mut UnixStream, (code, why): Refusal, more: &str) -> io::Result<()> {
    let error = serde_json::json!({"type": "authentication_error", "message": why});
    let body = serde_json::json!({"type": "error", "error": error}).to_string();
    write_answer(out, (&format!("{code} Refused"), more), body.as_bytes()).await
}

fn translate(req: &Request, auth: &ResolvedAuth) -> Result<Translation, Refusal> {
    let project = auth.account_id.as_deref();
    cloud_code::translate_request(&req.method, &req.path, &req.body, project)
}

async fn synthetic_refresh(out: &mut UnixStream, secret: &str) -> io::Result<()> {
    let jwt = oauth::dummy_jwt(secret);
    let body = serde_json::json!({
        "access_token": jwt,
        "id_token": jwt,
        "refresh_token": secret,
        "token_type": "Bearer",
        "expires_in": 2_592_000,
    })
    .to_string();
    write_answer(out, ("200 OK", ""), body.as_bytes()).await
}

pub(crate) fn signed(auth: &str, token: &Token) -> String {
    format!(
        "header = \"{}\"\n",
        quoted(&auth.replace("{token}", token.expose()))
    )
}

fn headers(req: &Request, proxy: &ProxyRecord, auth: &ResolvedAuth) -> String {
    let mut conf = String::new();
    let mut kept: Vec<(String, String)> = (req.heads.iter())
        .filter(|h| !dropped(&h.0, &proxy.strip))
        .cloned()
        .collect();
    let header = (proxy.oauth.as_ref()).and_then(|o| o.account_id_header.as_deref());
    if let (Some(header), Some(acct)) = (header, auth.account_id.as_deref()) {
        let lower = header.to_ascii_lowercase();
        kept.retain(|h| h.0 != lower);
        kept.push((lower, acct.to_owned()));
    }
    for (name, value) in &proxy.append {
        match kept.iter_mut().find(|h| h.0 == name.to_ascii_lowercase()) {
            Some(h) if h.1.split(',').any(|v| v.trim() == value) => {}
            Some(h) => h.1 = format!("{},{value}", h.1),
            None => kept.push((name.to_ascii_lowercase(), value.clone())),
        }
    }
    for (k, v) in kept {
        writeln!(conf, "header = \"{k}: {}\"", quoted(&v)).ok();
    }
    conf
}

enum RelayError {
    BeforeHeaders,
    AfterHeaders,
    Unauthorized,
}

fn before<E>(_: E) -> RelayError {
    RelayError::BeforeHeaders
}

fn after<E>(_: E) -> RelayError {
    RelayError::AfterHeaders
}

struct Call<'a> {
    proxy: &'a Proxy,
    key: &'a ProxyKey,
    model: bool,
}

impl Call<'_> {
    fn accepted(&self) {
        if self.model && self.proxy.refused().remove(&self.key.id) >= Some(KEEPS) {
            (self.proxy.refusals)(self.key, None);
        }
    }

    fn refused(&self, why: &str) {
        if !self.model {
            return;
        }
        let times = {
            let mut refused = self.proxy.refused();
            let times = refused.entry(self.key.id.clone()).or_default();
            *times = times.saturating_add(1);
            *times
        };
        if times >= KEEPS {
            (self.proxy.refusals)(self.key, Some(why));
        }
    }
}

async fn read_upstream_head(
    up: &mut BufReader<impl tokio::io::AsyncRead + Unpin>,
) -> Result<(String, Vec<String>), RelayError> {
    let (mut status, mut heads, mut line) = (String::new(), Vec::new(), String::new());
    loop {
        line.clear();
        if up.read_line(&mut line).await.map_err(before)? == 0 {
            return Err(RelayError::BeforeHeaders);
        }
        let trimmed = line.trim_end();
        if trimmed.starts_with("HTTP/") {
            status = trimmed
                .split_once(' ')
                .map_or("502".into(), |x| x.1.to_owned());
            heads.clear();
        } else if trimmed.is_empty() && !status.starts_with('1') {
            break;
        } else if !trimmed.is_empty() {
            heads.push(trimmed.to_owned());
        }
    }
    Ok((status, heads))
}

async fn rewrite_lines(
    up: &mut (impl AsyncBufRead + Unpin),
    out: &mut UnixStream,
    rewrite: fn(&str) -> String,
) -> io::Result<()> {
    let mut line = String::new();
    while up.read_line(&mut line).await? != 0 {
        out.write_all(rewrite(&line).as_bytes()).await?;
        line.clear();
    }
    Ok(())
}

async fn relay(
    up: &mut BufReader<impl tokio::io::AsyncRead + Unpin>,
    out: &mut UnixStream,
    (call, retry_401): (&Call<'_>, bool),
    reply: Reply,
) -> Result<String, RelayError> {
    let (status, heads) = read_upstream_head(up).await?;
    if retry_401 && status.starts_with("401") {
        return Err(RelayError::Unauthorized);
    }
    if status.starts_with('2') {
        call.accepted();
    }
    let reply = if status.starts_with("200") {
        reply
    } else {
        Reply::AsIs
    };
    if let Reply::Whole(rewrite) = reply {
        let mut raw = Vec::new();
        up.read_to_end(&mut raw).await.map_err(before)?;
        let body = rewrite(&raw).map_err(before)?;
        let sent = write_answer(out, (&status, ""), &body).await;
        sent.map_err(after)?;
        return Ok(status);
    }
    let cookie = ["set-cookie".to_owned()];
    let is_dropped = |h: &&String| h.split_once(':').is_some_and(|(k, _)| dropped(k, &cookie));
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for h in heads.iter().filter(|h| !is_dropped(h)) {
        write!(head, "{h}\r\n").ok();
    }
    head.push_str("connection: close\r\n\r\n");
    out.write_all(head.as_bytes()).await.map_err(after)?;
    if status.starts_with(REFUSED) {
        let mut body = Vec::new();
        let read = up.take(MAX_REFUSAL).read_to_end(&mut body).await;
        read.map_err(after)?;
        out.write_all(&body).await.map_err(after)?;
        call.refused(&refusal(&status, &body));
        return Ok(status);
    }
    let passed = match reply {
        Reply::Lines(rewrite) => rewrite_lines(up, out, rewrite).await,
        _ => tokio::io::copy(up, out).await.map(drop),
    };
    passed.map_err(after)?;
    Ok(status)
}

impl Proxy {
    /// The proxy over the keys and accounts beside the state file `state`, signing for `records`.
    #[must_use]
    pub fn beside(state: &Path, records: Records) -> Self {
        Self::beside_with_home(state, Path::new(""), records)
    }

    /// The proxy over `state` with host home directory `home` (for `default` OAuth credentials).
    #[must_use]
    pub fn beside_with_home(state: &Path, home: &Path, records: Records) -> Self {
        Self {
            keys: Keys::beside(state),
            signers: Signers::beside(state),
            store: Store::beside(state),
            scratch: state.with_file_name("proxy-bodies"),
            home: home.to_owned(),
            records,
            logins: Logins::default(),
            refused: Mutex::default(),
            refusals: Box::new(|_, _| {}),
        }
    }

    /// The same proxy, telling `refusals` when a key's calls keep getting 429 and when they go through again.
    #[must_use]
    pub fn telling(self, refusals: Refusals) -> Self {
        Self { refusals, ..self }
    }

    fn refused(&self) -> MutexGuard<'_, BTreeMap<String, u32>> {
        self.refused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Answers every connection `listener` accepts, until it closes.
    pub async fn serve(self: Arc<Self>, listener: UnixListener) {
        while let Ok((stream, _)) = listener.accept().await {
            let proxy = Arc::clone(&self);
            tokio::spawn(async move { proxy.answer(stream).await.ok() });
        }
    }

    fn check_route(
        &self,
        req: &Request,
    ) -> Result<(ProxyKey, Provider, ProxyRecord, String), Refusal> {
        let refused = || (401, NO_KEY.to_owned());
        let secret = extract_secret(req).ok_or_else(refused)?;
        let key = self.keys.live(&secret).ok_or_else(refused)?;
        let provider = (self.records)(&key.provider).ok_or_else(refused)?;
        let proxy = provider.proxy.clone().ok_or_else(refused)?;
        if !safe(&req.path, &proxy) {
            return Err((
                400,
                format!("path {:?} is outside the record's proxy.paths", req.path),
            ));
        }
        Ok((key, provider, proxy, secret))
    }

    async fn forward_once(
        &self,
        req: &Request,
        proxy: &ProxyRecord,
        auth: &ResolvedAuth,
        out: &mut UnixStream,
        (call, retry_401): (&Call<'_>, bool),
    ) -> Result<String, RelayError> {
        let (method, heads, sent) = match proxy.mode {
            ProxyMode::Passthrough => {
                let sent = Translation {
                    upstream_path: req.path.clone(),
                    body: req.body.clone(),
                    reply: Reply::AsIs,
                };
                (req.method.as_str(), headers(req, proxy, auth), sent)
            }
            ProxyMode::CloudCode => {
                let agent = quoted(cloud_code::USER_AGENT);
                let heads = format!(
                    "header = \"Content-Type: application/json\"\nheader = \"User-Agent: {agent}\"\n"
                );
                ("POST", heads, translate(req, auth).map_err(before)?)
            }
        };
        let mut conf = format!(
            "url = \"{}\"\n",
            quoted(&format!("{}{}", proxy.upstream, sent.upstream_path))
        );
        conf += &signed(&proxy.auth, &auth.token);
        conf += "header = \"Expect:\"\n";
        conf += &heads;
        let _body_guard = if sent.body.is_empty() {
            None
        } else {
            let body = TempBody::of(&self.scratch, &sent.body)?;
            let at = quoted(&body.0.display().to_string());
            writeln!(conf, "data-binary = \"@{at}\"").ok();
            Some(body)
        };
        let verb = match method {
            "HEAD" => "head".to_owned(),
            other => format!("request = \"{}\"\ndump-header = \"-\"", quoted(other)),
        };
        writeln!(conf, "{verb}").ok();
        let args = ["-sS", "-N", "-g", "--http1.1", "-K", "-"];
        let mut curl = curl(&args, conf).await.map_err(before)?;
        let status = match curl.stdout.take() {
            Some(up) => relay(&mut BufReader::new(up), out, (call, retry_401), sent.reply).await,
            None => Err(RelayError::BeforeHeaders),
        };
        curl.wait().await.ok();
        status
    }

    async fn answer(&self, stream: UnixStream) -> io::Result<()> {
        let mut stream = BufReader::new(stream);
        let read = read(&mut stream).await;
        let mut out = stream.into_inner();
        let req = match read {
            Ok(req) => req,
            Err(ReadError::Refuse(refusal)) => return refuse(&mut out, refusal, "").await,
            Err(ReadError::Io(err)) => return Err(err),
        };
        let (key, provider, proxy, secret) = match self.check_route(&req) {
            Ok(checked) => checked,
            Err(refusal) => return refuse(&mut out, refusal, NO_RETRY).await,
        };
        let clean_path = req.path.split('?').next().unwrap_or_default();
        if req.method == "POST" && proxy.synthetic_refresh_path.as_deref() == Some(clean_path) {
            return synthetic_refresh(&mut out, &secret).await;
        }
        match self
            .forward(&req, &key, (&provider, &proxy), &mut out)
            .await
        {
            Ok(()) => Ok(()),
            Err(refusal) => refuse(&mut out, refusal, "").await,
        }
    }

    async fn resolve(
        &self,
        provider: &Provider,
        key: &ProxyKey,
        refused: Option<&Token>,
    ) -> Result<ResolvedAuth, Refusal> {
        let name = key.account.as_str();
        let asked = self.store.reading(provider, name).id;
        let login = Login {
            store: &self.store,
            provider,
            name,
            home: &self.home,
        };
        let auth = oauth::resolve(&login, &self.logins, refused).await;
        let id = auth.as_ref().map_or(asked.as_ref(), |a| a.id.as_ref());
        self.signers.signed(&key.id, id.map(String::as_str));
        auth
    }

    async fn forward(
        &self,
        req: &Request,
        key: &ProxyKey,
        (provider, proxy): (&Provider, &ProxyRecord),
        out: &mut UnixStream,
    ) -> Result<(), Refusal> {
        let auth = self.resolve(provider, key, None).await?;
        if proxy.mode == ProxyMode::CloudCode {
            translate(req, &auth)?;
        }
        let call = Call {
            proxy: self,
            key,
            model: req.method == "POST",
        };
        let first = self.forward_once(req, proxy, &auth, out, (&call, auth.is_oauth));
        let mut done = first.await;
        if matches!(done, Err(RelayError::Unauthorized)) {
            let fresh = self.resolve(provider, key, Some(&auth.token)).await?;
            let again = self.forward_once(req, proxy, &fresh, out, (&call, false));
            done = again.await;
        }
        match done {
            Ok(status) if status.starts_with("401") && !auth.is_oauth => {
                let id = auth.id.as_deref();
                (self.store.reject(provider, &key.account, id, &auth.token)).ok();
                Ok(())
            }
            Ok(_) | Err(RelayError::AfterHeaders) => Ok(()),
            Err(RelayError::BeforeHeaders | RelayError::Unauthorized) => {
                Err((502, "upstream did not answer".to_owned()))
            }
        }
    }
}
