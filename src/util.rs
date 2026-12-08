//! Small helpers shared by the HTTP, room and signaling layers.

use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Local, TimeZone};
use serde_json::Value;
use uuid::Uuid;

pub const SESSION_COOKIE: &str = "gaming_calls_session";
pub const PREF_COOKIE: &str = "grape_pref";

pub fn now_secs() -> i64 {
    Local::now().timestamp()
}

pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

pub fn format_datetime(seconds: i64) -> String {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .unwrap_or_else(Local::now)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

pub fn format_iso(seconds: i64) -> String {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .unwrap_or_else(Local::now)
        .to_rfc3339()
}

/// 32 lowercase hex characters (128 bits). Used for session ids and the
/// discovery instance id; contains no user data.
pub fn random_hex() -> String {
    Uuid::new_v4().simple().to_string()
}

/// 48 lowercase hex characters (192 bits) for the long-lived preference key.
pub fn random_pref_key() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn random_nonce_u16() -> u16 {
    let bytes = Uuid::new_v4().into_bytes();
    u16::from_be_bytes([bytes[0], bytes[1]])
}

pub fn valid_session_id(value: &str) -> bool {
    (16..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn valid_pref_key(value: &str) -> bool {
    (32..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for header in headers.get_all(header::COOKIE) {
        if let Ok(text) = header.to_str() {
            for part in text.split(';') {
                let mut pair = part.trim().splitn(2, '=');
                if let (Some(key), Some(value)) = (pair.next(), pair.next()) {
                    if key.trim() == name {
                        return Some(value.trim().to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn cookie_header(name: &str, value: &str, max_age: i64, http_only: bool) -> HeaderValue {
    let mut cookie = format!(
        "{}={}; Path=/; Max-Age={}; Secure; SameSite=Lax",
        name, value, max_age
    );
    if http_only {
        cookie.push_str("; HttpOnly");
    }
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

pub fn clear_cookie_header(name: &str) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{}=; Path=/; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Secure; HttpOnly; SameSite=Lax",
        name
    ))
    .unwrap_or_else(|_| HeaderValue::from_static(""))
}

pub fn json_response(status: StatusCode, body: Value) -> Response {
    let mut response = (status, Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub fn ok_json(body: Value) -> Response {
    json_response(StatusCode::OK, body)
}

pub fn error_json(status: StatusCode, message: &str) -> Response {
    json_response(status, serde_json::json!({ "error": message }))
}

pub fn not_found(message: &str) -> Response {
    error_json(StatusCode::NOT_FOUND, message)
}

pub fn method_not_allowed() -> Response {
    error_json(StatusCode::METHOD_NOT_ALLOWED, "Requisição inválida")
}

pub fn csrf_error() -> Response {
    error_json(
        StatusCode::FORBIDDEN,
        "Sessão expirada. Recarregue a página",
    )
}

pub fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn trim_chars(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

pub fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// JSON intended to live inside a <script> block. Escaping <, >, & and the
/// JS line separators prevents breaking out of the block.
pub fn json_for_script(value: &Value) -> String {
    let raw = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    raw.replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn json_str_for_script(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

/// A profile avatar may be an image data URL (max 8 MB, matching the old
/// server) or the small gradient descriptor used by the UI.
pub fn valid_avatar(value: Option<&Value>) -> Option<String> {
    let raw = match value {
        Some(Value::String(text)) => text,
        Some(other) if !other.is_null() => &other.to_string(),
        _ => return None,
    };
    if raw.is_empty() {
        return None;
    }

    if let Some(rest) = raw.strip_prefix("data:image/") {
        let mut parts = rest.splitn(2, ';');
        let kind = parts.next().unwrap_or("");
        let tail = parts.next().unwrap_or("");
        let payload = tail.strip_prefix("base64,")?;
        let supported = matches!(kind, "png" | "jpeg" | "jpg" | "gif" | "webp");
        if supported
            && raw.len() <= 8 * 1024 * 1024
            && !payload.is_empty()
            && payload
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
        {
            return Some(raw.to_string());
        }
        return None;
    }

    let parsed: Value = serde_json::from_str(raw).ok()?;
    let object = parsed.as_object()?;
    if object.get("type")?.as_str()? != "gradient" {
        return None;
    }
    let color = object.get("color")?.as_str()?;
    let hex = color.strip_prefix('#')?;
    if (3..=8).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(parsed.to_string());
    }
    None
}

/// Browser-supplied data URL size guard used by the HTTP APIs.
pub fn text_size_ok(value: &str, max_bytes: usize) -> bool {
    value.len() <= max_bytes
}

pub fn header_value(value: &str) -> HeaderValue {
    HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static(""))
}
