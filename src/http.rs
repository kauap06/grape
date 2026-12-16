//! HTTPS routes, page rendering, APIs and static assets.
//!
//! Endpoint names and JSON fields mirror the PHP application so the existing
//! ES modules keep working untouched. HTML templates also come from the
//! original pages, with only the server-side variables replaced by Rust.

use crate::config::{
    self, Paths, Settings, APP_VERSION, PREF_LIFETIME_SECS, SESSION_LIFETIME_SECS,
};
use crate::discovery::{self, Discovery};
use crate::networking::{self, Adapter, NetworkState};
use crate::preferences::PreferencesStore;
use crate::rooms::{self, Participant, RoomInfo, RoomStore};
use crate::security::{self, CertBundle};
use crate::sessions::{SessionData, SessionStore};
use crate::signaling::{self, Hub};
use crate::util;
use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use include_dir::{include_dir, Dir};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

static ASSETS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/frontend/assets");
static INDEX_TEMPLATE: &str = include_str!("../frontend/index.html");
static ROOM_TEMPLATE: &str = include_str!("../frontend/room.html");

pub struct AppState {
    pub paths: Paths,
    pub rooms: Arc<RoomStore>,
    pub sessions: Arc<SessionStore>,
    pub preferences: Arc<PreferencesStore>,
    pub settings: Arc<Mutex<Settings>>,
    pub network: Arc<NetworkState>,
    pub discovery: Arc<Discovery>,
    pub hub: Arc<Hub>,
    pub security: CertBundle,
    pub https_port: u16,
    pub started_at: i64,
}

impl AppState {
    pub fn settings_snapshot(&self) -> Settings {
        self.settings
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn selected_adapter(&self) -> Option<Adapter> {
        let configured = self.settings_snapshot().host_address;
        if let Some(adapter) = self.network.selected(configured.as_deref()) {
            return Some(adapter);
        }
        self.network.refresh();
        self.network.selected(configured.as_deref())
    }

    pub fn selected_host(&self) -> Option<String> {
        self.selected_adapter().map(|adapter| adapter.address)
    }

    pub fn ws_url(&self, headers: &HeaderMap) -> String {
        format!("wss://{}/ws", host_header(headers, self.https_port))
    }
}

struct Ctx {
    session: SessionData,
    session_cookie: HeaderValue,
    pref_key: String,
    pref_cookie: Option<HeaderValue>,
}

fn context(state: &AppState, headers: &HeaderMap) -> Ctx {
    let (session, _) = state
        .sessions
        .ensure(util::cookie_value(headers, util::SESSION_COOKIE));
    let session_cookie = util::cookie_header(
        util::SESSION_COOKIE,
        &session.id,
        SESSION_LIFETIME_SECS,
        true,
    );
    let existing =
        util::cookie_value(headers, util::PREF_COOKIE).filter(|value| util::valid_pref_key(value));
    let (pref_key, pref_cookie) = match existing {
        Some(key) => (key, None),
        None => {
            let key = util::random_pref_key();
            let cookie = util::cookie_header(util::PREF_COOKIE, &key, PREF_LIFETIME_SECS, false);
            (key, Some(cookie))
        }
    };
    Ctx {
        session,
        session_cookie,
        pref_key,
        pref_cookie,
    }
}

fn apply_cookies(mut response: Response, ctx: &Ctx) -> Response {
    response
        .headers_mut()
        .append(header::SET_COOKIE, ctx.session_cookie.clone());
    if let Some(cookie) = &ctx.pref_cookie {
        response
            .headers_mut()
            .append(header::SET_COOKIE, cookie.clone());
    }
    add_common_headers(&mut response);
    response
}

fn add_common_headers(response: &mut Response) {
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    headers.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(
            "camera=(self), microphone=(self), display-capture=(self), geolocation=(), payment=()",
        ),
    );
}

const CSP_STYLE: &str = "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com";
const CSP_FONT: &str = "font-src 'self' https://fonts.gstatic.com data:";

fn page_response(body: String, ctx: &Ctx, nonce: &str, host: &str) -> Response {
    let mut response = Html(body).into_response();
    let csp = format!(
        "default-src 'self'; script-src 'self' 'nonce-{nonce}'; {CSP_STYLE}; {CSP_FONT}; img-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'self' wss://{host} blob:; frame-ancestors 'self'; base-uri 'self'; form-action 'self'; object-src 'none'"
    );
    if let Ok(value) = HeaderValue::from_str(&csp) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, value);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    apply_cookies(response, ctx)
}

fn json_ok(body: Value) -> Response {
    util::ok_json(body)
}

fn json_status(status: StatusCode, body: Value) -> Response {
    util::json_response(status, body)
}

fn forbidden_host() -> Response {
    json_status(
        StatusCode::FORBIDDEN,
        json!({"success": false, "error": "Somente neste computador"}),
    )
}

fn is_loopback(peer: &SocketAddr) -> bool {
    peer.ip().is_loopback()
}

fn host_header(headers: &HeaderMap, port: u16) -> String {
    let raw = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let valid = !raw.is_empty()
        && raw.len() <= 255
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".:-[]_".contains(&byte));
    if valid {
        raw.to_string()
    } else {
        format!("localhost:{port}")
    }
}

fn csrf_ok(state: &AppState, ctx: &Ctx, headers: &HeaderMap) -> bool {
    let token = headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    state.sessions.validate_csrf(&ctx.session.id, token)
}

fn parse_body(bytes: &Bytes) -> Option<Value> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    value.is_object().then_some(value)
}

fn app_config(state: &AppState, headers: &HeaderMap, ctx: &Ctx, room: Option<&RoomInfo>) -> Value {
    let settings = state.settings_snapshot();
    let preferences = state.preferences.get(&ctx.pref_key);
    let mut config = json!({
        "baseUrl": "",
        "wsUrl": state.ws_url(headers),
        "csrfToken": ctx.session.csrf,
        "preferences": preferences,
        "debug": settings.debug,
    });
    if let Some(room) = room {
        let object = config.as_object_mut().unwrap();
        object.insert(
            "room".to_string(),
            json!({
                "id": room.id,
                "name": room.name,
                "inviteCode": room.invite_code,
                "maxParticipants": room.max_participants,
            }),
        );
        object.insert(
            "user".to_string(),
            json!({
                "displayName": ctx.session.display_name.clone().unwrap_or_default(),
                "avatar": ctx.session.avatar.clone().unwrap_or_default(),
                "sessionId": ctx.session.id,
            }),
        );
        object.insert("webrtc".to_string(), signaling::webrtc_config());
    }
    config
}

fn config_script(nonce: &str, config: &Value) -> String {
    format!(
        "<script nonce=\"{}\">window.APP_CONFIG = {};</script>",
        nonce,
        util::json_for_script(config)
    )
}

fn nonce() -> String {
    util::random_hex()
}

fn render_index(state: &AppState, headers: &HeaderMap, ctx: &Ctx) -> (String, String) {
    let nonce = nonce();
    let config = app_config(state, headers, ctx, None);
    let name = ctx.session.display_name.clone().unwrap_or_default();
    let avatar = ctx.session.avatar.clone().unwrap_or_default();
    let initial = name
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    let mut html = INDEX_TEMPLATE.to_string();
    html = html.replace("{{VERSION}}", APP_VERSION);
    html = html.replace("{{AVATAR_INITIAL}}", &util::esc(&initial));
    html = html.replace("{{DISPLAY_NAME}}", &util::esc(&name));
    html = html.replace(
        "{{AVATAR_LABEL}}",
        if avatar.is_empty() {
            "Escolher foto"
        } else {
            "Trocar foto"
        },
    );
    html = html.replace(
        "{{AVATAR_REMOVE_HIDDEN}}",
        if avatar.is_empty() { " hidden" } else { "" },
    );
    html = html.replace("{{APP_CONFIG_SCRIPT}}", &config_script(&nonce, &config));
    html = html.replace("{{BOOT_NONCE}}", &nonce);
    (html, nonce)
}

fn render_room(
    state: &AppState,
    headers: &HeaderMap,
    ctx: &Ctx,
    room: &RoomInfo,
) -> (String, String) {
    let nonce = nonce();
    let config = app_config(state, headers, ctx, Some(room));
    let mut html = ROOM_TEMPLATE.to_string();
    html = html.replace("{{ROOM_NAME_ESCAPED}}", &util::esc(&room.name));
    html = html.replace("{{ROOM_CODE}}", &util::esc(&room.invite_code));
    html = html.replace("{{VERSION}}", APP_VERSION);
    html = html.replace("{{APP_CONFIG_SCRIPT}}", &config_script(&nonce, &config));
    (html, nonce)
}

async fn index_page(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let ctx = context(&state, &headers);
    let (html, nonce) = render_index(&state, &headers, &ctx);
    let host = host_header(&headers, state.https_port);
    page_response(html, &ctx, &nonce, &host)
}

#[derive(Deserialize)]
struct RoomQuery {
    code: Option<String>,
}

async fn room_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<RoomQuery>,
) -> Response {
    let code = query
        .code
        .unwrap_or_default()
        .trim()
        .to_uppercase()
        .chars()
        .filter(|ch| *ch != ' ' && *ch != '-')
        .collect::<String>();
    if code.is_empty() {
        return Redirect::temporary("/?error=invalid_room").into_response();
    }
    let room = match state.rooms.room_by_code(&code) {
        Some(room) => room,
        None => return Redirect::temporary("/?error=invalid_room").into_response(),
    };
    let ctx = context(&state, &headers);
    if ctx.session.id.is_empty() {
        return Redirect::temporary("/?error=invalid_room").into_response();
    }
    state
        .sessions
        .set_current_room(&ctx.session.id, Some(room.id));
    let (html, nonce) = render_room(&state, &headers, &ctx, &room);
    let host = host_header(&headers, state.https_port);
    page_response(html, &ctx, &nonce, &host)
}

async fn asset(AxumPath(path): AxumPath<String>) -> Response {
    if path.is_empty() || path.contains("..") || path.contains('\\') || path.starts_with('/') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(file) = ASSETS.get_file(path.as_str()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(&path)
        .first_or_octet_stream()
        .to_string();
    let cache = if path.ends_with(".js") || path.ends_with(".css") {
        "no-cache"
    } else {
        "public, max-age=86400"
    };
    let mut response = Response::new(Body::from(file.contents().to_vec()));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, util::header_value(&mime));
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, util::header_value(cache));
    add_common_headers(&mut response);
    response
}

async fn favicon() -> Response {
    Redirect::temporary("/assets/img/logo-grape-32.png").into_response()
}

async fn ca_pem(State(state): State<Arc<AppState>>) -> Response {
    let mut response = Response::new(Body::from(state.security.ca_pem.clone()));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-x509-ca-cert"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"grape-root.crt\""),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    add_common_headers(&mut response);
    response
}

async fn ca_der(State(state): State<Arc<AppState>>) -> Response {
    let mut response = Response::new(Body::from(state.security.ca_der.clone()));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-x509-ca-cert"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"grape-root.cer\""),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    add_common_headers(&mut response);
    response
}

async fn ca_installer(State(state): State<Arc<AppState>>) -> Response {
    let script = security::guest_installer_script(&state.security.ca_der);
    let mut response = Response::new(Body::from(script));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"install-ca-grape.bat\""),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    add_common_headers(&mut response);
    response
}

async fn preferences_get(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let ctx = context(&state, &headers);
    let preferences = state.preferences.get(&ctx.pref_key);
    apply_cookies(
        json_ok(json!({"success": true, "preferences": preferences})),
        &ctx,
    )
}

async fn preferences_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let Some(data) = parse_body(&bytes) else {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "Requisição inválida"}),
            ),
            &ctx,
        );
    };
    let allowed = [
        "profile",
        "devices",
        "uiPreferences",
        "roomSettings",
        "roomView",
        "cameraPos",
        "notificationsMuted",
    ];
    let mut clean = Map::new();
    if let Value::Object(object) = data {
        for key in allowed {
            if let Some(value) = object.get(key) {
                clean.insert(key.to_string(), value.clone());
            }
        }
    }
    let saved: Vec<String> = clean.keys().cloned().collect();
    if !state.preferences.save(&ctx.pref_key, Value::Object(clean)) {
        return apply_cookies(
            json_status(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"error": "Não foi possível salvar as preferências"}),
            ),
            &ctx,
        );
    }
    apply_cookies(json_ok(json!({"success": true, "saved": saved})), &ctx)
}

async fn reset(State(state): State<Arc<AppState>>, headers: HeaderMap, _bytes: Bytes) -> Response {
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    state.preferences.forget(&ctx.pref_key);
    state.rooms.delete_created_by(&ctx.session.id);
    state.rooms.remove_participant_sessions(&ctx.session.id);
    state.sessions.destroy(&ctx.session.id);
    let mut response = json_ok(json!({"success": true}));
    response.headers_mut().append(
        header::SET_COOKIE,
        util::clear_cookie_header(util::SESSION_COOKIE),
    );
    response.headers_mut().append(
        header::SET_COOKIE,
        util::clear_cookie_header(util::PREF_COOKIE),
    );
    add_common_headers(&mut response);
    response
}

async fn create_room(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let Some(input) = parse_body(&bytes) else {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "Digite o nome da sala"}),
            ),
            &ctx,
        );
    };
    let name = input
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "Digite o nome da sala"}),
            ),
            &ctx,
        );
    }
    if name.chars().count() > 100 {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "O nome da sala deve ter até 100 caracteres"}),
            ),
            &ctx,
        );
    }
    let max_participants = input
        .get("max_participants")
        .and_then(Value::as_u64)
        .unwrap_or(config::DEFAULT_ROOM_LIMIT as u64) as u32;
    if !(2..=10).contains(&max_participants) {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "Escolha entre 2 e 10 participantes"}),
            ),
            &ctx,
        );
    }
    let settings = input
        .get("settings")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let host_address = state
        .selected_adapter()
        .and_then(|adapter| adapter.address.parse::<Ipv4Addr>().ok());
    let room = state.rooms.create_room(
        name,
        &ctx.session.id,
        host_address,
        max_participants,
        settings,
    );
    state
        .sessions
        .set_current_room(&ctx.session.id, Some(room.id));
    let count = state.rooms.active_count(room.id);
    apply_cookies(
        json_status(
            StatusCode::CREATED,
            json!({"success": true, "room": room.to_json(count)}),
        ),
        &ctx,
    )
}

async fn join_room(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let Some(input) = parse_body(&bytes) else {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "Digite o código da sala"}),
            ),
            &ctx,
        );
    };
    let invite_code = input
        .get("invite_code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_uppercase();
    let display_name = input
        .get("display_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if invite_code.is_empty() {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "Digite o código da sala"}),
            ),
            &ctx,
        );
    }
    if display_name.is_empty() {
        return apply_cookies(
            json_status(StatusCode::BAD_REQUEST, json!({"error": "Digite seu nome"})),
            &ctx,
        );
    }
    if display_name.chars().count() > 20 {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"error": "O nome deve ter até 20 caracteres"}),
            ),
            &ctx,
        );
    }
    let room = match state.rooms.room_by_code(&invite_code) {
        Some(room) => room,
        None => {
            return apply_cookies(
                json_status(
                    StatusCode::NOT_FOUND,
                    json!({"error": "Sala não encontrada"}),
                ),
                &ctx,
            )
        }
    };
    let is_host = room.creator_session_id == ctx.session.id;
    if !is_host && !state.rooms.can_join(&room) {
        let locked = room.is_locked;
        let status = if locked {
            StatusCode::LOCKED
        } else {
            StatusCode::FORBIDDEN
        };
        return apply_cookies(
            json_status(
                status,
                json!({
                    "error": if locked { "A sala está trancada" } else { "A sala está cheia" },
                    "locked": locked,
                }),
            ),
            &ctx,
        );
    }
    let avatar = util::valid_avatar(input.get("avatar_data"));
    state
        .sessions
        .set_display_name(&ctx.session.id, display_name);
    if avatar.is_some() {
        state.sessions.set_avatar(&ctx.session.id, avatar.clone());
    }
    let Some(participant) =
        state
            .rooms
            .upsert_participant(room.id, &ctx.session.id, display_name, avatar, json!({}))
    else {
        return apply_cookies(
            json_status(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"error": "Não foi possível entrar na sala"}),
            ),
            &ctx,
        );
    };
    state
        .sessions
        .set_current_room(&ctx.session.id, Some(room.id));
    let count = state.rooms.active_count(room.id);
    apply_cookies(
        json_ok(json!({
            "success": true,
            "room": room.to_json(count),
            "participant": participant.to_json(),
            "websocket_url": state.ws_url(&headers),
        })),
        &ctx,
    )
}

async fn leave_room(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    _bytes: Bytes,
) -> Response {
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let Some(room_id) = ctx.session.current_room_id else {
        return apply_cookies(
            json_ok(json!({"success": true, "message": "Você não está em uma sala"})),
            &ctx,
        );
    };
    if let Some(participant) = state.rooms.participant(room_id, &ctx.session.id) {
        if participant.is_active {
            state.rooms.deactivate_participant(room_id, participant.id);
        }
    }
    state.sessions.set_current_room(&ctx.session.id, None);
    apply_cookies(
        json_ok(json!({"success": true, "message": "Você saiu da sala"})),
        &ctx,
    )
}

#[derive(Deserialize)]
struct StatusQuery {
    code: Option<String>,
}

async fn room_status(
    State(state): State<Arc<AppState>>,
    Query(query): Query<StatusQuery>,
) -> Response {
    let code = query.code.unwrap_or_default().trim().to_uppercase();
    if code.is_empty() {
        return json_status(
            StatusCode::BAD_REQUEST,
            json!({"error": "Digite o código da sala"}),
        );
    }
    let Some(room) = state.rooms.room_by_code(&code) else {
        return json_status(
            StatusCode::NOT_FOUND,
            json!({"error": "Sala não encontrada"}),
        );
    };
    let participants: Vec<Value> = state
        .rooms
        .active_participants(room.id)
        .iter()
        .map(Participant::to_json)
        .collect();
    let count = participants.len();
    json_ok(json!({
        "success": true,
        "room": room.to_json(count),
        "participants": participants,
        "can_join": state.rooms.can_join(&room),
    }))
}

async fn ca_status(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Response {
    let bundle = state.security.clone();
    match tokio::task::spawn_blocking(move || security::status_json(&bundle)).await {
        Ok(status) => {
            let mut body = status;
            if let Value::Object(object) = &mut body {
                object.insert("success".to_string(), Value::Bool(true));
                object.insert("serverLocal".to_string(), Value::Bool(is_loopback(&peer)));
            }
            json_ok(body)
        }
        Err(_) => json_status(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"success": false, "error": "Não foi possível verificar o certificado"}),
        ),
    }
}

/// Confirms the app window can be captured, like any other window.
///
/// The page calls this over HTTP instead of Tauri IPC: the IPC command needs an
/// ACL entry the bundle does not reliably carry, and this only concerns the
/// desktop window (a guest browsing the same room has nothing to change).
/// Requests from another machine are refused. `affinity` in the answer is what
/// Windows really reports: `0` means visible to screen and window captures.
async fn window_capture(ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Response {
    if !is_loopback(&peer) {
        return forbidden_host();
    }
    match crate::app::ensure_window_capturable() {
        Ok(applied) => {
            let affinity = crate::app::current_capture_affinity();
            json_ok(json!({
                "capturable": affinity == 0,
                "applied": applied,
                "affinity": affinity,
            }))
        }
        Err(error) => json_status(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"success": false, "error": error}),
        ),
    }
}

async fn ca_install(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    _bytes: Bytes,
) -> Response {
    if !is_loopback(&peer) {
        return forbidden_host();
    }
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let der = state.security.ca_der.clone();
    let result = tokio::task::spawn_blocking(move || security::install_ca(&der)).await;
    match result {
        Ok(Ok(())) => {
            if let Ok(mut settings) = state.settings.lock() {
                settings.ca_installed_thumbprint = Some(state.security.thumbprint.clone());
                let snapshot = settings.clone();
                drop(settings);
                let _ = snapshot.save(&state.paths);
            }
            let status = security::status_json(&state.security);
            let mut body = json!({"success": true, "status": status});
            if let Value::Object(object) = &mut body {
                object.insert("installed".to_string(), Value::Bool(true));
            }
            apply_cookies(json_ok(body), &ctx)
        }
        Ok(Err(error)) => apply_cookies(
            json_status(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"success": false, "error": error.to_string()}),
            ),
            &ctx,
        ),
        Err(_) => apply_cookies(
            json_status(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"success": false, "error": "Falha ao instalar o certificado"}),
            ),
            &ctx,
        ),
    }
}

async fn host_networks(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Response {
    if !is_loopback(&peer) {
        return forbidden_host();
    }
    let network = state.network.clone();
    let adapters = tokio::task::spawn_blocking(move || network.refresh())
        .await
        .unwrap_or_default();
    let settings = state.settings_snapshot();
    let selected = networking::select(&adapters, settings.host_address.as_deref()).cloned();
    json_ok(host_payload(
        &state,
        &adapters,
        selected.as_ref(),
        &settings,
    ))
}

fn host_payload(
    state: &AppState,
    adapters: &[Adapter],
    selected: Option<&Adapter>,
    settings: &Settings,
) -> Value {
    let networks: Vec<Value> = adapters
        .iter()
        .map(|adapter| {
            json!({
                "address": adapter.address,
                "label": adapter.label(),
                "description": adapter.description,
                "radmin": adapter.radmin,
                "broadcast": adapter.broadcast,
                "prefix": adapter.prefix,
                "interfaceIndex": adapter.interface_index,
                "selected": selected.map(|entry| entry.address == adapter.address).unwrap_or(false),
            })
        })
        .collect();
    let host = selected.map(|adapter| {
        json!({
            "address": adapter.address,
            "label": adapter.label(),
            "radmin": adapter.radmin,
            "url": format!("https://{}:{}/", adapter.address, state.https_port),
            "port": state.https_port,
        })
    });
    json!({
        "success": true,
        "configured": settings.host_address,
        "selected": selected.map(|adapter| adapter.address.clone()),
        "host": host,
        "networks": networks,
        "port": state.https_port,
        "discoveryEnabled": settings.discovery_enabled,
        "discovery": state.discovery.snapshot_json().get("network").cloned().unwrap_or(Value::Null),
    })
}

async fn host_select(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    if !is_loopback(&peer) {
        return forbidden_host();
    }
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let Some(input) = parse_body(&bytes) else {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"success": false, "error": "Requisição inválida"}),
            ),
            &ctx,
        );
    };
    let address = input
        .get("address")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let network = state.network.clone();
    let adapters = tokio::task::spawn_blocking(move || network.refresh())
        .await
        .unwrap_or_default();
    let chosen = if address.is_empty() {
        None
    } else {
        match adapters.iter().find(|adapter| adapter.address == address) {
            Some(adapter) => Some(adapter.address.clone()),
            None => {
                return apply_cookies(
                    json_status(
                        StatusCode::BAD_REQUEST,
                        json!({"success": false, "error": "Endereço indisponível"}),
                    ),
                    &ctx,
                )
            }
        }
    };
    if let Ok(mut settings) = state.settings.lock() {
        settings.host_address = chosen.clone();
        let snapshot = settings.clone();
        drop(settings);
        if let Err(error) = snapshot.save(&state.paths) {
            tracing::warn!("não foi possível salvar a interface escolhida: {error}");
        }
    }
    let settings = state.settings_snapshot();
    let selected = networking::select(&adapters, settings.host_address.as_deref()).cloned();
    apply_cookies(
        json_ok(host_payload(
            &state,
            &adapters,
            selected.as_ref(),
            &settings,
        )),
        &ctx,
    )
}

async fn discovery_rooms(State(state): State<Arc<AppState>>) -> Response {
    let snapshot = state.discovery.snapshot_json();
    let mut rooms: BTreeMap<String, Value> = BTreeMap::new();
    for room in state.discovery.remote_rooms() {
        if let Some(code) = room.get("code").and_then(Value::as_str) {
            rooms.insert(code.to_uppercase(), room);
        }
    }
    for room in state.rooms.discoverable(None) {
        if let Some(code) = room.get("code").and_then(Value::as_str) {
            rooms.insert(code.to_uppercase(), room);
        }
    }
    json_ok(json!({
        "success": true,
        "protocol": 1,
        "network": snapshot.get("network").cloned().unwrap_or(Value::Null),
        "rooms": rooms.into_values().collect::<Vec<_>>(),
        "updatedAt": snapshot.get("updatedAt").cloned().unwrap_or(Value::Null),
    }))
}

async fn discovery_check(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let ctx = context(&state, &headers);
    if !csrf_ok(&state, &ctx, &headers) {
        return apply_cookies(util::csrf_error(), &ctx);
    }
    let Some(input) = parse_body(&bytes) else {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"success": false, "error": "Requisição inválida"}),
            ),
            &ctx,
        );
    };
    let code = input
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_uppercase();
    if code.is_empty() {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"success": false, "error": "Código inválido"}),
            ),
            &ctx,
        );
    }
    if let Some(room) = state.rooms.room_by_code(&code) {
        let count = state.rooms.active_count(room.id);
        return apply_cookies(
            json_ok(json!({
                "success": true,
                "available": true,
                "roomFound": true,
                "canJoin": state.rooms.can_join(&room),
                "participants": count,
                "maxParticipants": room.max_participants,
            })),
            &ctx,
        );
    }
    if !state.discovery.network_available() {
        return apply_cookies(
            json_status(
                StatusCode::CONFLICT,
                json!({"success": false, "error": "Descoberta indisponível nesta rede"}),
            ),
            &ctx,
        );
    }
    let Some(remote) = state.discovery.remote_room(&code) else {
        return apply_cookies(
            json_status(
                StatusCode::NOT_FOUND,
                json!({"success": false, "error": "Sala não encontrada na rede"}),
            ),
            &ctx,
        );
    };
    // The code only carries the host IPv4 (plus a nonce); the HTTPS port is
    // the one the host itself announced.
    let Some((host, _nonce)) = rooms::decode_room_code(&remote.code) else {
        return apply_cookies(
            json_status(
                StatusCode::BAD_REQUEST,
                json!({"success": false, "error": "Código inválido"}),
            ),
            &ctx,
        );
    };
    let result = discovery::probe_room(&host.to_string(), &remote.code, remote.port).await;
    apply_cookies(json_ok(result), &ctx)
}

async fn ws_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let Some(session_id) = util::cookie_value(&headers, util::SESSION_COOKIE)
        .filter(|value| util::valid_session_id(value))
    else {
        return (
            StatusCode::BAD_REQUEST,
            "Sessão expirada. Recarregue a página",
        )
            .into_response();
    };
    if state.sessions.get(&session_id).is_none() {
        return (
            StatusCode::BAD_REQUEST,
            "Sessão expirada. Recarregue a página",
        )
            .into_response();
    }
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        let expected = host_header(&headers, state.https_port);
        let origin_host = origin
            .split("://")
            .nth(1)
            .unwrap_or("")
            .trim_end_matches('/');
        if origin_host != expected {
            return (StatusCode::FORBIDDEN, "Origem inválida").into_response();
        }
    }
    let hub = state.hub.clone();
    ws.max_message_size(2 * 1024 * 1024)
        .max_frame_size(2 * 1024 * 1024)
        .on_upgrade(move |socket| handle_socket(socket, hub, session_id))
}

async fn handle_socket(socket: WebSocket, hub: Arc<Hub>, session_id: String) {
    let (conn_id, mut rx, mut close_rx) = hub.register();
    let (mut sink, mut stream) = socket.split();
    let writer = tokio::spawn(async move {
        loop {
            tokio::select! {
                message = rx.recv() => {
                    match message {
                        Some(message) => {
                            if sink.send(message).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
                changed = close_rx.changed() => {
                    if changed.is_err() || *close_rx.borrow() {
                        let _ = sink
                            .send(Message::Close(Some(axum::extract::ws::CloseFrame {
                                code: 1000,
                                reason: "Encerrando".into(),
                            })))
                            .await;
                        break;
                    }
                }
            }
        }
    });

    while let Some(message) = stream.next().await {
        match message {
            Ok(Message::Text(text)) => {
                hub.handle_message(conn_id, text.as_str(), &session_id);
            }
            Ok(Message::Binary(_)) => {
                hub.send_error_public(conn_id, "INVALID_PAYLOAD", "Mensagem inválida");
            }
            Ok(Message::Close(_)) => break,
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
            Err(_) => break,
        }
    }
    hub.disconnect(conn_id);
    writer.abort();
}

async fn fallback() -> Response {
    let mut response = (
        StatusCode::NOT_FOUND,
        Html("<!doctype html><meta charset=\"utf-8\"><title>Grape</title><p>Página não encontrada.</p>"),
    )
        .into_response();
    add_common_headers(&mut response);
    response
}


pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(index_page))
        .route("/index.php", get(index_page))
        .route("/room.php", get(room_page))
        .route("/ws", get(ws_handler))
        .route("/assets/{*path}", get(asset))
        .route("/favicon.ico", get(favicon))
        .route("/ca.crt", get(ca_pem))
        .route("/ca.cer", get(ca_der))
        .route("/install-ca.bat", get(ca_installer))
        .route(
            "/api/preferences.php",
            get(preferences_get).post(preferences_post),
        )
        .route("/api/reset.php", post(reset))
        .route("/api/rooms/create.php", post(create_room))
        .route("/api/rooms/join.php", post(join_room))
        .route("/api/rooms/leave.php", post(leave_room))
        .route("/api/rooms/status.php", get(room_status))
        .route("/api/ca-status.php", get(ca_status))
        .route("/api/ca/install.php", post(ca_install))
        .route("/api/host/networks.php", get(host_networks))
        .route("/api/host/select.php", post(host_select))
        .route("/api/discovery/rooms.php", get(discovery_rooms))
        .route("/api/discovery/check.php", post(discovery_check))
        .route("/api/window/capture.php", post(window_capture))
        .fallback(fallback)
        .layer(axum::extract::DefaultBodyLimit::max(12 * 1024 * 1024))
        .with_state(state)
}
