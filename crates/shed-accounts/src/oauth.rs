use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use shed_core::{clock, rfc3339};
use shed_proto::{ErrorCode, OAuthRefreshFormat, Provider, ProxyOAuth, RpcError};

use crate::check::keychain;
use crate::proxy::{curl, quoted};
use crate::store::{DEFAULT, Setup, Store, owners, write_private};
use crate::token::Token;

const REFRESH_TIMEOUT: Duration = Duration::from_secs(30);
const REFRESH_LIMIT: u64 = 1 << 20;
const EXPIRY_SKEW_SECS: u64 = 60;
const MS_FROM: u64 = 10_000_000_000;
pub use shed_core::b64::{decode_url as b64url_decode, dummy_jwt, encode_url as b64url_encode};

pub(crate) struct ResolvedAuth {
    pub(crate) id: Option<String>,
    pub(crate) token: Token,
    pub(crate) account_id: Option<String>,
    pub(crate) is_oauth: bool,
}

#[derive(Default)]
pub(crate) struct Logins(Mutex<BTreeMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>);

impl Logins {
    fn lock(&self, file: &Path) -> Arc<tokio::sync::Mutex<()>> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(all.entry(file.to_owned()).or_default())
    }
}

pub(crate) struct Login<'a> {
    pub(crate) store: &'a Store,
    pub(crate) provider: &'a Provider,
    pub(crate) name: &'a str,
    pub(crate) home: &'a Path,
}

struct OAuthState {
    id: Option<String>,
    file: PathBuf,
    keychain: bool,
    raw: Value,
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_at: Option<u64>,
    account_id: Option<String>,
    refresh_url: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
}

/// Extracts a `shk-` proxy key directly or from a placeholder JWT payload.
#[must_use]
pub fn extract_proxy_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("shk-") {
        return Some(trimmed.to_owned());
    }
    let payload = jwt_payload(trimmed)?;
    let mut named = (["shed_key", "sub"].into_iter()).filter_map(|f| payload.get(f)?.as_str());
    named.find(|v| v.starts_with("shk-")).map(str::to_owned)
}

/// Decodes the JSON payload of a JWT token, if well-formed.
#[must_use]
pub fn jwt_payload(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let _head = parts.next()?;
    let middle = parts.next()?;
    let bytes = b64url_decode(middle)?;
    serde_json::from_slice(&bytes).ok()
}

fn jwt_expiry(token: &str) -> Option<u64> {
    jwt_payload(token)?.get("exp")?.as_u64()
}

fn parse_expiry(val: &Value) -> Option<u64> {
    let secs = |n: u64| if n > MS_FROM { n / 1000 } else { n };
    if let Some(n) = val.as_u64() {
        return Some(secs(n));
    }
    let text = val.as_str()?.trim();
    let number = text.parse().ok().map(secs);
    number.or_else(|| rfc3339::parse(text).map(|(secs, _)| secs))
}

fn signed_out(why: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::AccountSignedOut, why)
}

fn io(why: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::Io, why)
}

fn read_json_file(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn read_keychain(provider: &Provider, folder: Option<&Path>) -> Option<Value> {
    let creds = (provider.credentials.as_ref()).filter(|c| !c.keychain.is_empty())?;
    let (status, out, _) = keychain(creds, folder, REFRESH_LIMIT).await.ok()?;
    if !status.success() {
        return None;
    }
    serde_json::from_slice(out.trim_ascii_end()).ok()
}

/// Whether `name` has either a live setup token file or an interactive OAuth credential file on this host.
#[must_use]
pub fn has_credentials(store: &Store, provider: &Provider, name: &str, home: &Path) -> bool {
    let account = store.account(provider, name).ok();
    if (account.as_ref().and_then(|a| a.token)).is_some_and(|t| !t.rejected) {
        return true;
    }
    let Some(oauth) = provider.proxy.as_ref().and_then(|p| p.oauth.as_ref()) else {
        return false;
    };
    let dir = if name == DEFAULT {
        owners(provider, home)
    } else {
        store.folder(provider, name).ok().flatten()
    };
    let signed_in = || {
        let flow = account.and_then(|a| a.flow);
        flow.is_some_and(|f| f.state != shed_proto::flow::account::State::SignedOut)
    };
    dir.is_some_and(|d| d.join(&oauth.file).is_file() || (oauth.keychain && signed_in()))
}

fn ptr_str(val: &Value, ptr: &str) -> Option<String> {
    val.pointer(ptr)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

async fn load_oauth_state(login: &Login<'_>, oauth: &ProxyOAuth) -> Result<OAuthState, RpcError> {
    let Login {
        store,
        provider,
        name,
        home,
    } = *login;
    let agent = &provider.agent;
    let (folder, id) = store.whose(provider, name)?;
    let folder = folder.or_else(|| owners(provider, home).filter(|_| name == DEFAULT));
    let dir = folder.ok_or_else(|| {
        let why = format!("{agent}/{name} has no credential folder");
        RpcError::new(ErrorCode::NoAccount, why)
    })?;
    let file = dir.join(&oauth.file);
    let named_folder = (name != DEFAULT).then_some(dir.as_path());
    let from_kc = if oauth.keychain {
        read_keychain(provider, named_folder).await
    } else {
        None
    };
    let file = fs::canonicalize(&file).unwrap_or(file);
    let keychain = from_kc.is_some();
    let read = || from_kc.or_else(|| read_json_file(&file));
    let raw = store.while_still(provider, name, id.as_deref(), read)?;
    let raw = raw.ok_or_else(|| {
        let at = file.display();
        signed_out(format!("{agent}/{name} has no OAuth credentials at {at}"))
    })?;
    let held = |ptr: &Option<String>| ptr_str(&raw, ptr.as_deref()?);
    let access_token = ptr_str(&raw, &oauth.access_token);
    let refresh_token = ptr_str(&raw, &oauth.refresh_token);
    let expires_at = (oauth.expires_at.as_deref())
        .and_then(|p| raw.pointer(p))
        .and_then(parse_expiry)
        .or_else(|| access_token.as_deref().and_then(jwt_expiry));
    let account_id = held(&oauth.account_id);
    let refresh_url = held(&oauth.token_uri_pointer).or_else(|| oauth.refresh_url.clone());
    let client_id = held(&oauth.client_id_pointer).or_else(|| oauth.client_id.clone());
    let client_secret = held(&oauth.client_secret_pointer);
    Ok(OAuthState {
        id,
        file,
        keychain,
        raw,
        access_token,
        refresh_token,
        expires_at,
        account_id,
        refresh_url,
        client_id,
        client_secret,
    })
}

fn set_pointer(root: &mut Value, ptr: &str, new_val: Value) {
    let parts: Vec<&str> = ptr.trim_start_matches('/').split('/').collect();
    let whole = parts.iter().all(|p| !p.is_empty());
    let Some((last, folders)) = parts.split_last().filter(|_| whole) else {
        return;
    };
    let mut cur = root;
    for part in folders {
        if !cur.is_object() {
            *cur = json!({});
        }
        let Some(map) = cur.as_object_mut() else {
            return;
        };
        cur = map.entry((*part).to_owned()).or_insert_with(|| json!({}));
    }
    if let Some(map) = cur.as_object_mut() {
        map.insert((*last).to_owned(), new_val);
    }
}

fn expiry_like(old: &Value, secs: u64) -> Option<Value> {
    let in_unit = |n: u64| if n > MS_FROM { secs * 1000 } else { secs };
    if let Some(n) = old.as_u64() {
        return Some(Value::from(in_unit(n)));
    }
    let text = old.as_str()?.trim();
    if let Ok(n) = text.parse::<u64>() {
        return Some(Value::from(in_unit(n).to_string()));
    }
    let (_, form) = rfc3339::parse(text)?;
    Some(Value::from(form.write(secs)))
}

fn build_refresh_config(state: &OAuthState, oauth: &ProxyOAuth) -> Result<String, RpcError> {
    let url = state
        .refresh_url
        .as_deref()
        .ok_or_else(|| RpcError::new(ErrorCode::Internal, "OAuth refresh URL is not configured"))?;
    let refresh_tok = (state.refresh_token.as_deref())
        .ok_or_else(|| signed_out("OAuth credentials have no refresh_token"))?;
    let mut pairs = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_tok),
    ];
    pairs.extend(state.client_id.as_deref().map(|id| ("client_id", id)));
    pairs.extend((state.client_secret.as_deref()).map(|sec| ("client_secret", sec)));
    let mut conf = format!("url = \"{}\"\n", quoted(url));
    match oauth.refresh_format {
        OAuthRefreshFormat::Form => {
            for (k, v) in pairs {
                writeln!(conf, "data-urlencode = \"{k}={}\"", quoted(v)).ok();
            }
        }
        OAuthRefreshFormat::Json => {
            let body = pairs.into_iter().collect::<Value>().to_string();
            conf.push_str("header = \"Content-Type: application/json\"\n");
            writeln!(conf, "data-raw = \"{}\"", quoted(&body)).ok();
        }
    }
    Ok(conf)
}

fn apply_refresh_response(
    login: &Login<'_>,
    state: &mut OAuthState,
    oauth: &ProxyOAuth,
    stdout: &[u8],
) -> Result<(), RpcError> {
    let parsed: Value = serde_json::from_slice(stdout)
        .map_err(|_| signed_out("OAuth token refresh returned non-JSON"))?;
    let new_access = ptr_str(&parsed, "/access_token")
        .ok_or_else(|| signed_out("OAuth refresh response held no access_token"))?;
    let sent = state.refresh_token.take();
    let raw = &mut state.raw;
    set_pointer(raw, &oauth.access_token, new_access.clone().into());
    if let Some(new_refresh) = ptr_str(&parsed, "/refresh_token") {
        set_pointer(raw, &oauth.refresh_token, new_refresh.into());
    }
    if let (Some(exp_ptr), Some(expires_in)) = (
        oauth.expires_at.as_deref(),
        parsed.get("expires_in").and_then(Value::as_u64),
    ) {
        let new_exp = clock::unix_now().saturating_add(expires_in);
        if let Some(stored) = raw.pointer(exp_ptr).and_then(|v| expiry_like(v, new_exp)) {
            set_pointer(raw, exp_ptr, stored);
        }
    }
    let bytes = serde_json::to_vec_pretty(raw).map_err(|e| unsaved(&state.file, &e))?;
    let file = &state.file;
    let save = || {
        let now = read_json_file(file).and_then(|now| ptr_str(&now, &oauth.refresh_token));
        if now != sent {
            return Err(unsaved(file, &"another login is there now"));
        }
        write_private(file, &bytes).map_err(|e| unsaved(file, &e))
    };
    let id = state.id.as_deref();
    (login
        .store
        .while_still(login.provider, login.name, id, save))??;
    state.access_token = Some(new_access);
    Ok(())
}

fn unsaved(file: &Path, why: &dyn std::fmt::Display) -> RpcError {
    let file = file.display();
    io(format!(
        "the refreshed login could not be saved to {file}: {why}; sign in again"
    ))
}

fn check_writable(file: &Path) -> Result<(), RpcError> {
    let probe = file.with_extension("probe");
    let wrote = write_private(&probe, b"");
    fs::remove_file(&probe).ok();
    wrote.map_err(|e| {
        let file = file.display();
        io(format!(
            "{file} cannot be written, so its login is not refreshed: {e}"
        ))
    })
}

async fn refresh_oauth(
    login: &Login<'_>,
    state: &mut OAuthState,
    oauth: &ProxyOAuth,
) -> Result<(), RpcError> {
    let conf = build_refresh_config(state, oauth)?;
    check_writable(&state.file)?;
    let args = ["-sS", "--max-time", "30", "-K", "-"];
    let child =
        (curl(&args, conf).await).map_err(|(at, e)| io(format!("curl refresh{at}: {e}")))?;
    let out = clock::timeout(REFRESH_TIMEOUT, child.output())
        .await
        .map_err(|_| io("OAuth token refresh timed out"))?
        .map_err(|e| io(format!("curl refresh wait: {e}")))?;
    if !out.status.success() {
        return Err(signed_out("OAuth token refresh failed"));
    }
    apply_refresh_response(login, state, oauth, &out.stdout)
}

impl OAuthState {
    fn usable(&self, refused: Option<&Token>) -> Option<ResolvedAuth> {
        let soon = clock::unix_now().saturating_add(EXPIRY_SKEW_SECS);
        if self.expires_at.is_some_and(|exp| exp <= soon) {
            return None;
        }
        self.fresh()
            .filter(|auth| refused.is_none_or(|old| !old.same(&auth.token)))
    }

    fn fresh(&self) -> Option<ResolvedAuth> {
        Some(ResolvedAuth {
            id: self.id.clone(),
            token: Token::from_raw(self.access_token.clone()?),
            account_id: self.account_id.clone(),
            is_oauth: true,
        })
    }
}

fn expired_keychain(provider: &Provider, name: &str) -> String {
    let agent = &provider.agent;
    let token = if provider.token.is_some() {
        format!(", or save a setup token: `shed account login {agent} {name} --token`")
    } else {
        String::new()
    };
    format!(
        "{agent}/{name}'s login has expired, and shed never refreshes one kept in the keychain: use {agent} once on this host with that account{token}"
    )
}

pub(crate) async fn resolve(
    login: &Login<'_>,
    logins: &Logins,
    refused: Option<&Token>,
) -> Result<ResolvedAuth, (u16, String)> {
    let Login {
        store,
        provider,
        name,
        ..
    } = *login;
    let agent = &provider.agent;
    let (id, setup) = (store.setup(provider, name)).map_err(|e| (502, e.message))?;
    let refusal = match setup {
        Setup::Live(token) => {
            return Ok(ResolvedAuth {
                id,
                token,
                account_id: None,
                is_oauth: false,
            });
        }
        Setup::Refused => Some(format!(
            "the upstream refused {agent}/{name}'s token: `shed account login {agent} {name} --token`"
        )),
        Setup::None => None,
    };
    let Some(oauth) = provider.proxy.as_ref().and_then(|p| p.oauth.as_ref()) else {
        let none =
            || format!("{agent}/{name} has no setup token and no [proxy.oauth] configuration");
        return Err(refusal.map_or_else(|| (502, none()), |why| (401, why)));
    };
    let load = || load_oauth_state(login, oauth);
    let gone = |e: RpcError| (401, refusal.clone().unwrap_or(e.message));
    let first = load().await.map_err(gone)?;
    if let Some(auth) = first.usable(refused) {
        return Ok(auth);
    }
    let lock = logins.lock(&first.file);
    let _one = lock.lock().await;
    let mut state = load().await.map_err(gone)?;
    if let Some(auth) = state.usable(refused) {
        return Ok(auth);
    }
    if state.keychain {
        return Err((401, expired_keychain(provider, name)));
    }
    let failed = match refresh_oauth(login, &mut state, oauth).await {
        Ok(()) => return state.fresh().ok_or((502, "no access token".to_owned())),
        Err(e) => e.message,
    };
    let by_host = load().await.ok().and_then(|s| s.usable(refused));
    by_host.ok_or((401, failed))
}
