//! End-to-end tests against the real Windows server binary.
//!
//! These tests start `grape.exe --server-only`, validate the HTTPS chain with
//! the generated Root CA, exercise the JSON API with cookies/CSRF and connect
//! two WebSocket clients to verify chat and WebRTC signaling relay.

use futures_util::{SinkExt, StreamExt};
use grape::security;
use reqwest::{Client, Response, StatusCode};
use serde_json::{json, Value};
use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream as AsyncTcpStream;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{client_async, WebSocketStream};

const PORT: u16 = 8443;
const BASE: &str = "https://localhost:8443";

struct Server {
    child: Child,
    dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

async fn wait_for_server(client: &Client, dir: &Path) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(40);
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", PORT)).is_ok() {
            if let Ok(response) = client.get(format!("{BASE}/api/ca-status.php")).send().await {
                if response.status().is_success() {
                    return Ok(());
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let stderr = fs::read_to_string(dir.join("stderr.log")).unwrap_or_default();
    Err(format!("servidor não iniciou; stderr: {stderr}"))
}

fn set_cookie(response: &Response) -> Option<String> {
    let pairs: Vec<String> = response
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| {
            let pair = value.split(';').next()?.trim();
            (pair.starts_with("gaming_calls_session=") || pair.starts_with("grape_pref="))
                .then(|| pair.to_string())
        })
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

fn extract_csrf(html: &str) -> String {
    let marker = "\"csrfToken\":\"";
    let start = html.find(marker).expect("csrfToken ausente") + marker.len();
    let end = html[start..].find('"').expect("csrfToken incompleto");
    html[start..start + end].to_string()
}

async fn new_session(client: &Client) -> (String, String) {
    let response = client.get(format!("{BASE}/")).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = set_cookie(&response).expect("cookie de sessão ausente");
    let html = response.text().await.unwrap();
    let csrf = extract_csrf(&html);
    (cookie, csrf)
}

async fn post_json(client: &Client, path: &str, cookie: &str, csrf: &str, body: Value) -> Response {
    client
        .post(format!("{BASE}{path}"))
        .header(reqwest::header::COOKIE, cookie)
        .header("X-CSRF-Token", csrf)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let value = response.json().await.unwrap_or(Value::Null);
    (status, value)
}

type Ws = WebSocketStream<tokio_rustls::client::TlsStream<AsyncTcpStream>>;

async fn connect_ws(cookie: &str, ca_der: &[u8]) -> Ws {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(rustls::pki_types::CertificateDer::from(ca_der.to_vec()))
        .unwrap();
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let tcp = AsyncTcpStream::connect(("localhost", PORT)).await.unwrap();
    let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
    let tls = connector.connect(name, tcp).await.unwrap();
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = format!("wss://localhost:{PORT}/ws")
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        tokio_tungstenite::tungstenite::http::header::COOKIE,
        tokio_tungstenite::tungstenite::http::HeaderValue::from_str(cookie).unwrap(),
    );
    let (socket, response) = client_async(request, tls).await.unwrap();
    assert_eq!(response.status().as_u16(), 101);
    socket
}

async fn send_ws(socket: &mut Ws, value: Value) {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn next_ws(socket: &mut Ws) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(8), socket.next())
            .await
            .expect("timeout aguardando WebSocket")
            .expect("WebSocket fechou")
            .expect("erro de WebSocket");
        match message {
            Message::Text(text) => return serde_json::from_str(text.as_str()).unwrap(),
            Message::Ping(_) | Message::Pong(_) => continue,
            Message::Close(frame) => panic!("WebSocket fechou: {frame:?}"),
            _ => continue,
        }
    }
}

async fn expect_type(socket: &mut Ws, expected: &str) -> Value {
    loop {
        let value = next_ws(socket).await;
        if value.get("type").and_then(Value::as_str) == Some(expected) {
            return value;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn end_to_end_rooms_chat_and_signaling() {
    security::init_crypto();
    let dir = std::env::temp_dir().join(format!("grape-e2e-{}", stamp()));
    fs::create_dir_all(&dir).unwrap();
    let stderr = fs::File::create(dir.join("stderr.log")).unwrap();
    let stdout = fs::File::create(dir.join("stdout.log")).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_grape"))
        .args([
            "--server-only",
            "--no-ca-install",
            "--data-dir",
            dir.to_str().unwrap(),
            "--port",
            "8443",
        ])
        .env("RUST_LOG", "grape=debug")
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("iniciar grape.exe");
    let server = Server {
        child,
        dir: dir.clone(),
    };

    // The first client accepts the freshly generated CA; after reading it we
    // use a validating client for every other request.
    let bootstrap = Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    wait_for_server(&bootstrap, &dir).await.unwrap();
    let ca_der = bootstrap
        .get(format!("{BASE}/ca.cer"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let client = Client::builder()
        .add_root_certificate(reqwest::Certificate::from_der(&ca_der).unwrap())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();

    let (host_cookie, host_csrf) = new_session(&client).await;
    let page = client
        .get(format!("{BASE}/"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !page.contains("{{"),
        "template placeholder leaked into index"
    );
    assert!(page.contains("Grape"));
    let ca = client
        .get(format!("{BASE}/api/ca-status.php"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(ca["serverLocal"], true);
    let installer = client
        .get(format!("{BASE}/install-ca.bat"))
        .send()
        .await
        .unwrap();
    let installer_body = installer.text().await.unwrap();
    assert!(installer_body.contains("certutil -user -addstore"));
    assert!(installer_body.contains("GRAPE_CA_B64="));

    // CSRF is required for state-changing requests.
    let no_csrf = client
        .post(format!("{BASE}/api/rooms/create.php"))
        .header(reqwest::header::COOKIE, &host_cookie)
        .json(&json!({"name": "Sem CSRF", "max_participants": 2}))
        .send()
        .await
        .unwrap();
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);

    let (status, prefs) = json(
        post_json(
            &client,
            "/api/preferences.php",
            &host_cookie,
            &host_csrf,
            json!({"profile": {"displayName": "Ana Clara"}}),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "prefs: {prefs}");
    let saved = client
        .get(format!("{BASE}/api/preferences.php"))
        .header(reqwest::header::COOKIE, &host_cookie)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(saved["preferences"]["profile"]["displayName"], "Ana Clara");

    let (status, created) = json(
        post_json(
            &client,
            "/api/rooms/create.php",
            &host_cookie,
            &host_csrf,
            json!({"name": "Sala E2E", "max_participants": 2, "settings": {"video": true}}),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create: {created}");
    let code = created["room"]["invite_code"].as_str().unwrap().to_string();
    assert!(
        code.starts_with('G') && code.len() == 12,
        "código inesperado {code}"
    );

    let room_page = client
        .get(format!("{BASE}/room.php?code={code}"))
        .header(reqwest::header::COOKIE, &host_cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !room_page.contains("{{"),
        "template placeholder leaked into room"
    );
    assert!(room_page.contains(&code));

    let (guest_cookie, guest_csrf) = new_session(&client).await;
    let (status, joined) = json(
        post_json(
            &client,
            "/api/rooms/join.php",
            &guest_cookie,
            &guest_csrf,
            json!({"invite_code": code, "display_name": "Jogador"}),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {joined}");
    assert_eq!(joined["room"]["participant_count"], 1);

    let mut host_ws = connect_ws(&host_cookie, &ca_der).await;
    send_ws(&mut host_ws, json!({"type": "join", "payload": {"room_code": code, "session_id": session_from_cookie(&host_cookie)}})).await;
    let host_joined = expect_type(&mut host_ws, "joined").await;
    assert_eq!(host_joined["payload"]["is_host"], true);

    let mut guest_ws = connect_ws(&guest_cookie, &ca_der).await;
    send_ws(&mut guest_ws, json!({"type": "join", "payload": {"room_code": code, "session_id": session_from_cookie(&guest_cookie)}})).await;
    let guest_joined = expect_type(&mut guest_ws, "joined").await;
    assert_eq!(guest_joined["payload"]["is_host"], false);
    expect_type(&mut host_ws, "participant-joined").await;

    send_ws(
        &mut guest_ws,
        json!({"type": "chat-message", "payload": {"message": "Olá da sala"}}),
    )
    .await;
    let chat = expect_type(&mut host_ws, "chat-message").await;
    assert_eq!(chat["payload"]["message"], "Olá da sala");
    assert_eq!(chat["payload"]["display_name"], "Jogador");

    let host_session = session_from_cookie(&host_cookie);
    send_ws(&mut guest_ws, json!({"type": "offer", "payload": {"target_session_id": host_session, "data": {"type": "offer", "sdp": "v=0"}}})).await;
    let offer = expect_type(&mut host_ws, "offer").await;
    assert_eq!(offer["payload"]["data"]["sdp"], "v=0");
    send_ws(&mut host_ws, json!({"type": "answer", "payload": {"target_session_id": session_from_cookie(&guest_cookie), "data": {"type": "answer", "sdp": "v=1"}}})).await;
    let answer = expect_type(&mut guest_ws, "answer").await;
    assert_eq!(answer["payload"]["data"]["sdp"], "v=1");

    // Room limit: a third session cannot enter a two-person room.
    let (third_cookie, third_csrf) = new_session(&client).await;
    let (status, _) = json(
        post_json(
            &client,
            "/api/rooms/join.php",
            &third_cookie,
            &third_csrf,
            json!({"invite_code": code, "display_name": "Extra"}),
        )
        .await,
    )
    .await;
    assert!(status == StatusCode::FORBIDDEN || status == StatusCode::LOCKED);

    // Host moderation: kick removes the guest and frees the slot.
    send_ws(&mut host_ws, json!({"type": "admin-kick", "payload": {"target_session_id": session_from_cookie(&guest_cookie)}})).await;
    let kicked = expect_type(&mut guest_ws, "kicked").await;
    assert_eq!(kicked["type"], "kicked");
    // The browser closes the socket after showing the kick notice; do the
    // same here so the server can remove the participant and notify the host.
    let _ = guest_ws.close(None).await;
    expect_type(&mut host_ws, "participant-left").await;
    let status = client
        .get(format!("{BASE}/api/rooms/status.php?code={code}"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(status["room"]["participant_count"], 1);

    // Host-only operations are available only to the creator.
    send_ws(
        &mut host_ws,
        json!({"type": "rename-room", "payload": {"name": "Sala Renomeada"}}),
    )
    .await;
    let renamed = expect_type(&mut host_ws, "room-renamed").await;
    assert_eq!(renamed["payload"]["name"], "Sala Renomeada");
    send_ws(
        &mut host_ws,
        json!({"type": "admin-lock", "payload": {"locked": true}}),
    )
    .await;
    expect_type(&mut host_ws, "room-lock").await;
    let (status, _) = json(
        post_json(
            &client,
            "/api/rooms/join.php",
            &third_cookie,
            &third_csrf,
            json!({"invite_code": code, "display_name": "Extra"}),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::LOCKED);

    // Reset clears the session and its room. The room page closes its socket
    // before the home page can call reset, so mirror that order here.
    let _ = host_ws.close(None).await;
    let (status, _) = json(
        post_json(
            &client,
            "/api/reset.php",
            &host_cookie,
            &host_csrf,
            json!({}),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let missing = client
        .get(format!("{BASE}/api/rooms/status.php?code={code}"))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(missing, StatusCode::NOT_FOUND);

    // Keep the handle alive until all assertions finish.
    let _ = &server;
}

fn session_from_cookie(cookie: &str) -> String {
    cookie
        .split(';')
        .find_map(|part| part.trim().strip_prefix("gaming_calls_session="))
        .unwrap()
        .to_string()
}
