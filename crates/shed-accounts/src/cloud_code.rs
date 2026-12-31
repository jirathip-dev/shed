use serde_json::{Value, json};

pub(crate) const USER_AGENT: &str =
    "antigravity/acp/1.5.2 (aidev_client; host_path=shed/0; proxy_client=antigravity/sdk)";

pub(crate) struct Translation {
    pub(crate) upstream_path: String,
    pub(crate) body: Vec<u8>,
    pub(crate) reply: Reply,
}

pub(crate) enum Reply {
    AsIs,
    Whole(fn(&[u8]) -> Result<Vec<u8>, String>),
    Lines(fn(&str) -> String),
}

pub(crate) fn translate_request(
    method: &str,
    path: &str,
    body: &[u8],
    project: Option<&str>,
) -> Result<Translation, (u16, String)> {
    let (clean, query) = path.split_once('?').unwrap_or((path, ""));
    let project = project.filter(|p| !p.is_empty()).ok_or_else(|| {
        (
            502,
            "OAuth credentials lack a project identifier for cloud-code mode".to_owned(),
        )
    })?;
    if method == "GET" && matches!(clean, "/v1beta/models" | "/v1/models") {
        return Ok(Translation {
            upstream_path: "/v1internal:fetchAvailableModels".to_owned(),
            body: json!({ "project": project }).to_string().into_bytes(),
            reply: Reply::Whole(translate_models_response),
        });
    }
    let rest = clean
        .strip_prefix("/v1beta/models/")
        .or_else(|| clean.strip_prefix("/v1/models/"));
    if method == "POST"
        && let Some((model, action)) = rest.and_then(|r| r.split_once(':'))
        && !model.is_empty()
        && matches!(action, "streamGenerateContent" | "generateContent")
    {
        let inner: Value = if body.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(body)
                .map_err(|_| (400, "invalid JSON request body".to_owned()))?
        };
        let wrapped = json!({
            "project": project,
            "model": model,
            "request": inner,
        })
        .to_string()
        .into_bytes();
        let suffix = if query.is_empty() {
            String::new()
        } else {
            format!("?{query}")
        };
        return Ok(Translation {
            upstream_path: format!("/v1internal:{action}{suffix}"),
            body: wrapped,
            reply: if action == "streamGenerateContent" {
                Reply::Lines(unwrap_sse_line)
            } else {
                Reply::Whole(|body| Ok(unwrap_json_body(body)))
            },
        });
    }
    Err((400, format!("unsupported cloud-code gateway path {path:?}")))
}

fn translate_models_response(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let parsed: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid models response: {e}"))?;
    let mut out = Vec::new();
    if let Some(map) = parsed.get("models").and_then(Value::as_object) {
        for (id, info) in map {
            let name = if id.starts_with("models/") {
                id.clone()
            } else {
                format!("models/{id}")
            };
            let display = info
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(id.as_str());
            out.push(json!({
                "name": name,
                "displayName": display,
                "supportedGenerationMethods": ["generateContent", "streamGenerateContent"],
            }));
        }
    } else if let Some(arr) = parsed.get("models").and_then(Value::as_array) {
        for item in arr {
            out.push(item.clone());
        }
    }
    serde_json::to_vec(&json!({ "models": out })).map_err(|e| e.to_string())
}

fn unwrap_sse_line(line: &str) -> String {
    unwrapped(line).unwrap_or_else(|| line.to_owned())
}

fn unwrapped(line: &str) -> Option<String> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let payload = trimmed.strip_prefix("data:")?.trim();
    let parsed: Value = serde_json::from_str(payload).ok()?;
    let inner = parsed.get("response")?;
    let eol = if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    Some(format!("data: {inner}{eol}"))
}

fn unwrap_json_body(bytes: &[u8]) -> Vec<u8> {
    let parsed: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let inner = parsed.get("response").map(serde_json::to_vec);
    inner.and_then(Result::ok).unwrap_or_else(|| bytes.to_vec())
}
