use agent_client_protocol::v1::schema::{
    AudioContent, ContentBlock, EmbeddedResource, EmbeddedResourceResource, ImageContent,
    PromptCapabilities, ResourceLink, TextResourceContents,
};
use std::fs;
use std::path::Path;

pub(super) const BLOCK_MAX: u64 = 5 << 20;
pub(super) const TEXT_MAX: u64 = 1 << 20;

pub(super) fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|i| chunk.get(i).copied().map_or(0, u32::from));
        let n = (a << 16) | (b << 8) | c;
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            let sextet = usize::try_from((n >> shift) & 63).unwrap_or(0);
            let digit = ABC.get(sextet).copied().map_or('=', char::from);
            out.push(if i <= chunk.len() { digit } else { '=' });
        }
    }
    out
}

pub(super) fn file_uri(path: &Path) -> String {
    let encoded: String = (path.to_string_lossy().bytes())
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'~' | b'/' => {
                char::from(b).into()
            }
            b => format!("%{b:02X}"),
        })
        .collect();
    format!("file://{encoded}")
}

pub(super) fn mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "json" => "application/json",
        "csv" => "text/csv",
        "md" => "text/markdown",
        "html" => "text/html",
        _ => return None,
    })
}

pub(super) fn attachment(path: &Path, can: &PromptCapabilities) -> ContentBlock {
    let (uri, mime) = (file_uri(path), mime(path));
    let size = fs::metadata(path).map_or(u64::MAX, |m| m.len());
    let read = || fs::read(path).ok();
    let kind = mime.and_then(|m| m.split('/').next());
    let block = match (kind, mime) {
        (Some("image"), Some(m)) if can.image && size <= BLOCK_MAX => {
            read().map(|b| ContentBlock::Image(ImageContent::new(base64(&b), m)))
        }
        (Some("audio"), Some(m)) if can.audio && size <= BLOCK_MAX => {
            read().map(|b| ContentBlock::Audio(AudioContent::new(base64(&b), m)))
        }
        (Some("image" | "audio"), _) => None,
        _ if can.embedded_context && size < TEXT_MAX => {
            let text = read().and_then(|b| String::from_utf8(b).ok());
            text.filter(|t| !t.contains('\0')).map(|t| {
                let text = TextResourceContents::new(t, uri.clone());
                let text = text.mime_type(mime.unwrap_or("text/plain").to_owned());
                let embedded = EmbeddedResourceResource::TextResourceContents(text);
                ContentBlock::Resource(EmbeddedResource::new(embedded))
            })
        }
        _ => None,
    };
    block.unwrap_or_else(|| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let link = ResourceLink::new(name, uri).mime_type(mime.map(str::to_owned));
        ContentBlock::ResourceLink(link.size(i64::try_from(size).ok()))
    })
}
