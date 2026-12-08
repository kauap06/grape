//! UDP room discovery on the selected LAN/Radmin interface.
//!
//! This is the same announcement protocol the PHP daemon used (port 45873,
//! magic "grape.discovery", protocol 1, 3 s interval, 9 s TTL), so a Rust host
//! and an old Grape host can still see each other. No internet service is used.

use crate::config::{Paths, Settings, DEFAULT_DISCOVERY_PORT};
use crate::networking::{self, Adapter, NetworkState};
use crate::rooms::{self, RoomStore};
use crate::security;
use crate::util;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UdpSocket;
use tokio_rustls::TlsConnector;

const MAGIC: &str = "grape.discovery";
const PROTOCOL: u32 = 1;
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(3);
const DETECT_INTERVAL: Duration = Duration::from_secs(20);
const TTL_MS: i64 = 9_000;
const MAX_ROOMS: usize = 32;
const MAX_PACKET: usize = 8_192;

#[derive(Clone)]
struct NetworkInfo {
    state: &'static str,
    available: Option<bool>,
    label: String,
    host: String,
    broadcast: String,
    prefix: u8,
    interface_index: u32,
    error: Option<String>,
    checked_at: i64,
}

impl NetworkInfo {
    fn starting() -> Self {
        Self {
            state: "starting",
            available: None,
            label: String::new(),
            host: String::new(),
            broadcast: String::new(),
            prefix: 0,
            interface_index: 0,
            error: None,
            checked_at: util::now_ms(),
        }
    }

    fn unavailable(error: &str) -> Self {
        Self {
            state: "unavailable",
            available: Some(false),
            label: String::new(),
            host: String::new(),
            broadcast: String::new(),
            prefix: 0,
            interface_index: 0,
            error: Some(error.to_string()),
            checked_at: util::now_ms(),
        }
    }

    fn from_adapter(adapter: &Adapter) -> Self {
        Self {
            state: "available",
            available: Some(true),
            label: adapter.label(),
            host: adapter.address.clone(),
            broadcast: adapter.broadcast.clone(),
            prefix: adapter.prefix,
            interface_index: adapter.interface_index,
            error: None,
            checked_at: util::now_ms(),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "state": self.state,
            "available": self.available,
            "label": self.label,
            "host": self.host,
            "broadcast": self.broadcast,
            "prefix": self.prefix,
            "interfaceIndex": self.interface_index,
            "error": self.error,
            "checkedAt": self.checked_at,
        })
    }
}

#[derive(Clone)]
pub struct RemoteRoom {
    pub code: String,
    pub host: String,
    /// HTTPS port announced by the host (the code itself carries no port).
    pub port: u16,
    source: String,
    expires_at: i64,
    value: Value,
}

struct Inner {
    network: NetworkInfo,
    rooms: HashMap<String, RemoteRoom>,
    updated_at: i64,
}

pub struct Discovery {
    inner: Mutex<Inner>,
    network: Arc<NetworkState>,
    rooms: Arc<RoomStore>,
    settings: Arc<Mutex<Settings>>,
    paths: Paths,
    instance_id: String,
    discovery_port: u16,
}

impl Discovery {
    pub fn new(
        network: Arc<NetworkState>,
        rooms: Arc<RoomStore>,
        settings: Arc<Mutex<Settings>>,
        paths: Paths,
    ) -> Self {
        let discovery_port = settings
            .lock()
            .map(|guard| guard.discovery_port)
            .unwrap_or(DEFAULT_DISCOVERY_PORT);
        Self {
            inner: Mutex::new(Inner {
                network: NetworkInfo::starting(),
                rooms: HashMap::new(),
                updated_at: util::now_ms(),
            }),
            network,
            rooms,
            settings,
            paths,
            instance_id: util::random_hex(),
            discovery_port,
        }
    }

    pub fn snapshot_json(&self) -> Value {
        let inner = self.inner.lock().unwrap();
        let now = util::now_ms();
        let mut rooms: Vec<Value> = inner
            .rooms
            .values()
            .filter(|room| room.expires_at >= now)
            .map(|room| room.value.clone())
            .collect();
        rooms.sort_by(|a, b| {
            a.get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase()
                .cmp(
                    &b.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase(),
                )
                .then_with(|| {
                    a.get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .cmp(b.get("code").and_then(Value::as_str).unwrap_or(""))
                })
        });
        json!({
            "protocol": PROTOCOL,
            "network": inner.network.to_json(),
            "rooms": rooms,
            "updatedAt": inner.updated_at,
        })
    }

    /// Rooms seen from other hosts, without local rooms (the HTTP layer merges
    /// the local list, exactly like the PHP endpoint did).
    pub fn remote_rooms(&self) -> Vec<Value> {
        let inner = self.inner.lock().unwrap();
        let now = util::now_ms();
        inner
            .rooms
            .values()
            .filter(|room| room.expires_at >= now)
            .map(|room| room.value.clone())
            .collect()
    }

    pub fn remote_room(&self, code: &str) -> Option<RemoteRoom> {
        let inner = self.inner.lock().unwrap();
        inner.rooms.get(&code.to_uppercase()).cloned()
    }

    pub fn network_available(&self) -> bool {
        self.inner
            .lock()
            .map(|inner| inner.network.state == "available")
            .unwrap_or(false)
    }

    fn mark_unavailable(&self, error: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.network = NetworkInfo::unavailable(error);
        inner.updated_at = util::now_ms();
    }

    fn state_file(&self) -> std::path::PathBuf {
        self.paths.data.join("discovery-state.json")
    }

    fn write_state(&self) {
        let snapshot = self.snapshot_json();
        let path = self.state_file();
        if let Ok(text) = serde_json::to_vec(&snapshot) {
            let _ = crate::config::write_atomic(&path, &text);
        }
    }

    pub async fn run(self: Arc<Self>) {
        let settings = match self.settings.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        if !settings.discovery_enabled {
            self.mark_unavailable("Descoberta local desativada");
            self.write_state();
            return;
        }

        let socket = match UdpSocket::bind(("0.0.0.0", self.discovery_port)).await {
            Ok(socket) => socket,
            Err(error) => {
                tracing::warn!("descoberta UDP indisponível: {error}");
                self.mark_unavailable("Não foi possível abrir a porta de descoberta");
                self.write_state();
                return;
            }
        };
        if let Err(error) = socket.set_broadcast(true) {
            tracing::warn!("broadcast UDP indisponível: {error}");
        }

        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut current: Option<Adapter> = None;
        let mut last_detect = Instant::now() - DETECT_INTERVAL;
        let mut last_configured: Option<String> = None;
        let mut last_announce = Instant::now() - ANNOUNCE_INTERVAL;
        let mut last_write = Instant::now();
        let mut dirty = false;
        let mut buffer = vec![0u8; MAX_PACKET];
        self.write_state();

        loop {
            tokio::select! {
                received = socket.recv_from(&mut buffer) => {
                    let Ok((length, peer)) = received else { continue; };
                    if length == 0 || length > MAX_PACKET {
                        continue;
                    }
                    dirty |= self.handle_packet(&buffer[..length], peer, current.as_ref());
                }
                _ = ticker.tick() => {
                    let configured = self
                        .settings
                        .lock()
                        .ok()
                        .and_then(|guard| guard.host_address.clone());
                    if configured != last_configured {
                        last_configured = configured.clone();
                        last_detect = Instant::now() - DETECT_INTERVAL;
                    }
                    if last_detect.elapsed() >= DETECT_INTERVAL {
                        last_detect = Instant::now();
                        let adapters = self.network.refresh();
                        let selected = networking::select(&adapters, configured.as_deref()).cloned();
                        let changed = match (&current, &selected) {
                            (None, None) => false,
                            (Some(_), None) | (None, Some(_)) => true,
                            (Some(a), Some(b)) => {
                                a.address != b.address
                                    || a.prefix != b.prefix
                                    || a.broadcast != b.broadcast
                            }
                        };
                        if changed {
                            let mut inner = self.inner.lock().unwrap();
                            inner.rooms.clear();
                            inner.updated_at = util::now_ms();
                            drop(inner);
                        }
                        current = selected;
                        let mut inner = self.inner.lock().unwrap();
                        inner.network = match &current {
                            Some(adapter) => NetworkInfo::from_adapter(adapter),
                            None => NetworkInfo::unavailable("Nenhuma interface de rede disponível"),
                        };
                        inner.updated_at = util::now_ms();
                        drop(inner);
                        dirty = true;
                    }

                    let now = util::now_ms();
                    {
                        let mut inner = self.inner.lock().unwrap();
                        let before = inner.rooms.len();
                        inner.rooms.retain(|_, room| room.expires_at >= now);
                        if inner.rooms.len() != before {
                            inner.updated_at = now;
                            dirty = true;
                        }
                    }

                    if let Some(adapter) = current.as_ref() {
                        if last_announce.elapsed() >= ANNOUNCE_INTERVAL {
                            last_announce = Instant::now();
                            if let Err(error) = self.announce(&socket, adapter).await {
                                tracing::debug!("anúncio de descoberta falhou: {error}");
                            }
                        }
                    }

                    if dirty || last_write.elapsed() >= Duration::from_secs(2) {
                        self.write_state();
                        last_write = Instant::now();
                        dirty = false;
                    }
                }
            }
        }
    }

    async fn announce(&self, socket: &UdpSocket, adapter: &Adapter) -> std::io::Result<()> {
        let mut payload_rooms = self.rooms.announceable(&adapter.address);
        // The code carries the host IPv4 plus a random nonce (never the port,
        // which is fixed): keep only rooms whose code still points at the
        // interface being used right now.
        payload_rooms.retain(|room| {
            room.get("code")
                .and_then(Value::as_str)
                .and_then(rooms::decode_room_code)
                .map(|(host, _nonce)| host.to_string() == adapter.address)
                .unwrap_or(false)
        });

        let packet = loop {
            let announcement = json!({
                "magic": MAGIC,
                "protocol": PROTOCOL,
                "instanceId": self.instance_id,
                "sentAt": util::now_ms(),
                "host": adapter.address,
                "port": rooms::CODE_PORT,
                "signalingPath": "/ws",
                "rooms": payload_rooms,
            });
            let encoded = serde_json::to_vec(&announcement).unwrap_or_default();
            if encoded.len() <= MAX_PACKET {
                break announcement;
            }
            if payload_rooms.is_empty() {
                return Ok(());
            }
            payload_rooms.pop();
        };
        let bytes = serde_json::to_vec(&packet).unwrap_or_default();
        if let Some(broadcast) = networking::parse_ipv4(&adapter.broadcast) {
            let _ = socket
                .send_to(&bytes, SocketAddr::from((broadcast, self.discovery_port)))
                .await;
        }
        let _ = socket
            .send_to(
                &bytes,
                SocketAddr::from((Ipv4Addr::BROADCAST, self.discovery_port)),
            )
            .await;
        Ok(())
    }

    fn handle_packet(&self, packet: &[u8], peer: SocketAddr, adapter: Option<&Adapter>) -> bool {
        let Some(adapter) = adapter else {
            return false;
        };
        let Some(sender) = peer.ip().to_string().parse::<Ipv4Addr>().ok() else {
            return false;
        };
        let Some(local) = networking::parse_ipv4(&adapter.address) else {
            return false;
        };
        if sender == local || !networking::same_subnet(sender, local, adapter.prefix) {
            return false;
        }
        let Some(announcement) = decode_announcement(packet, sender) else {
            return false;
        };
        if announcement.instance_id == self.instance_id {
            return false;
        }
        let now = util::now_ms();
        let mut inner = self.inner.lock().unwrap();
        inner
            .rooms
            .retain(|_, room| room.source != announcement.instance_id);
        for room in announcement.rooms {
            let value = json!({
                "id": room.id,
                "code": room.code,
                "name": room.name,
                "host": announcement.host,
                "port": announcement.port,
                "scheme": "https",
                "signalingPath": "/ws",
                "participants": room.participants,
                "maxParticipants": room.max_participants,
                "lastSeenAt": now,
                "expiresAt": now + TTL_MS,
                "source": announcement.instance_id,
            });
            inner.rooms.insert(
                room.code.clone(),
                RemoteRoom {
                    code: room.code,
                    host: announcement.host.clone(),
                    port: announcement.port,
                    source: announcement.instance_id.clone(),
                    expires_at: now + TTL_MS,
                    value,
                },
            );
            if inner.rooms.len() >= MAX_ROOMS {
                break;
            }
        }
        inner.updated_at = now;
        true
    }
}

struct Announcement {
    instance_id: String,
    host: String,
    port: u16,
    rooms: Vec<AnnouncedRoom>,
}

struct AnnouncedRoom {
    id: u64,
    code: String,
    name: String,
    participants: u64,
    max_participants: u64,
}

fn decode_announcement(packet: &[u8], sender: Ipv4Addr) -> Option<Announcement> {
    if packet.is_empty() || packet.len() > MAX_PACKET {
        return None;
    }
    let data: Value = serde_json::from_slice(packet).ok()?;
    if data.get("magic")?.as_str()? != MAGIC || data.get("protocol")?.as_u64()? != PROTOCOL as u64 {
        return None;
    }
    let instance_id = data.get("instanceId")?.as_str()?.trim().to_lowercase();
    if instance_id.len() != 32 || !instance_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let host = data.get("host")?.as_str()?.trim();
    if host != sender.to_string() || !networking::is_shareable(sender) {
        return None;
    }
    let port = data.get("port")?.as_u64()? as u16;
    if port != rooms::CODE_PORT {
        return None;
    }
    let mut announced = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for room in data.get("rooms")?.as_array()?.iter().take(MAX_ROOMS) {
        let Some(code) = room.get("code").and_then(Value::as_str) else {
            continue;
        };
        let code = code.trim().to_uppercase();
        // The second value packed in the code is a random nonce, not the
        // port: comparing it with `port` discarded every announced room.
        let Some((decoded_host, _nonce)) = rooms::decode_room_code(&code) else {
            continue;
        };
        if decoded_host != sender || !seen.insert(code.clone()) {
            continue;
        }
        let id = room.get("id").and_then(Value::as_u64).unwrap_or(0);
        let max = room
            .get("maxParticipants")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let participants = room
            .get("participants")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let name = sanitize_name(room.get("name").and_then(Value::as_str).unwrap_or(""));
        if id == 0 || !(2..=10).contains(&max) || participants > max || name.is_empty() {
            continue;
        }
        announced.push(AnnouncedRoom {
            id,
            code,
            name,
            participants,
            max_participants: max,
        });
    }
    Some(Announcement {
        instance_id,
        host: host.to_string(),
        port,
        rooms: announced,
    })
}

fn sanitize_name(value: &str) -> String {
    let filtered: String = value
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    util::trim_chars(&util::collapse_whitespace(&filtered), 100)
}

/// Availability probe used by /api/discovery/check.php. TLS verification is
/// deliberately disabled here, exactly like the old PHP cURL check: this is a
/// reachability test, not a trusted data fetch, and the WebView still validates
/// the certificate when the user opens the room.
pub async fn probe_room(host: &str, code: &str, port: u16) -> Value {
    let config = security::probe_client_config();
    let connector = TlsConnector::from(config);
    let server_name = match rustls::pki_types::ServerName::try_from(host.to_string()) {
        Ok(name) => name,
        Err(_) => return probe_error("Host indisponível"),
    };
    let address = format!("{host}:{port}");
    let stream = match tokio::time::timeout(
        Duration::from_millis(1500),
        tokio::net::TcpStream::connect(&address),
    )
    .await
    {
        Ok(Ok(stream)) => stream,
        _ => return probe_error("Host indisponível"),
    };
    let mut tls = match tokio::time::timeout(
        Duration::from_millis(2000),
        connector.connect(server_name, stream),
    )
    .await
    {
        Ok(Ok(tls)) => tls,
        _ => return probe_error("Host indisponível"),
    };
    let request = format!(
        "GET /api/rooms/status.php?code={} HTTP/1.1\r\nHost: {}:{}\r\nUser-Agent: Grape discovery check\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        percent_encoding::utf8_percent_encode(code, percent_encoding::NON_ALPHANUMERIC),
        host,
        port
    );
    if tls.write_all(request.as_bytes()).await.is_err() {
        return probe_error("Não foi possível falar com o host");
    }
    let mut response = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(2500);
    loop {
        let mut chunk = [0u8; 4096];
        match tokio::time::timeout_at(deadline, tls.read(&mut chunk)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(read)) => {
                response.extend_from_slice(&chunk[..read]);
                if response.len() > 65_536 {
                    break;
                }
            }
            _ => break,
        }
    }
    parse_probe_response(&response, code)
}

fn probe_error(message: &str) -> Value {
    json!({
        "success": true,
        "available": false,
        "roomFound": Value::Null,
        "message": message,
    })
}

fn parse_probe_response(response: &[u8], code: &str) -> Value {
    let text = String::from_utf8_lossy(response);
    let (head, body) = match text.split_once("\r\n\r\n") {
        Some(parts) => parts,
        None => return probe_error("Resposta inesperada do host"),
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(0);
    if status == 0 {
        return probe_error("Não foi possível falar com o host");
    }
    if status == 404 {
        return json!({
            "success": true,
            "available": true,
            "roomFound": false,
            "message": "A sala foi encerrada",
        });
    }
    let data: Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(_) => return probe_error("Resposta inesperada do host"),
    };
    let invite = data
        .get("room")
        .and_then(|room| room.get("invite_code"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if status != 200 || data.get("success").and_then(Value::as_bool) != Some(true) || invite != code
    {
        return json!({
            "success": true,
            "available": (200..500).contains(&status),
            "roomFound": Value::Null,
            "message": "Resposta inesperada do host",
        });
    }
    json!({
        "success": true,
        "available": true,
        "roomFound": true,
        "canJoin": data.get("can_join").and_then(Value::as_bool).unwrap_or(false),
        "participants": data.get("room").and_then(|room| room.get("participant_count")).and_then(Value::as_u64).unwrap_or(0),
        "maxParticipants": data.get("room").and_then(|room| room.get("max_participants")).and_then(Value::as_u64).unwrap_or(0),
    })
}
