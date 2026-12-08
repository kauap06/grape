//! WebSocket signaling: rooms, WebRTC relay, chat, moderation and heartbeats.
//!
//! Media never passes through Rust. The WebView keeps using RTCPeerConnection;
//! this module only relays SDP/ICE and room events over the same HTTPS port,
//! preserving the protocol the existing frontend already speaks.

use crate::config::{MAX_WS_MESSAGE_BYTES, ROOM_DELETION_GRACE_SECS};
use crate::rooms::{Participant, RoomInfo, RoomStore, MUTE_HOST, MUTE_SELF, MUTE_UNMUTED};
use crate::util;
use axum::extract::ws::Message;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};

const RATE_LIMIT_MESSAGES: u32 = 100;
const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);

struct Conn {
    tx: mpsc::UnboundedSender<Message>,
    close: watch::Sender<bool>,
    room_id: Option<u32>,
    session_id: Option<String>,
    participant_id: Option<u64>,
    awaiting_pong: bool,
    last_ping: Option<Instant>,
    rate_start: Instant,
    rate_count: u32,
}

struct Inner {
    conns: HashMap<u64, Conn>,
    mute_seq: HashMap<u32, u64>,
    deletions: HashMap<u32, u64>,
    next_token: u64,
}

pub struct Hub {
    rooms: Arc<RoomStore>,
    inner: Mutex<Inner>,
    next_conn: AtomicU64,
}

impl Hub {
    pub fn new(rooms: Arc<RoomStore>) -> Self {
        Self {
            rooms,
            inner: Mutex::new(Inner {
                conns: HashMap::new(),
                mute_seq: HashMap::new(),
                deletions: HashMap::new(),
                next_token: 1,
            }),
            next_conn: AtomicU64::new(1),
        }
    }


    pub fn register(&self) -> (u64, mpsc::UnboundedReceiver<Message>, watch::Receiver<bool>) {
        let id = self.next_conn.fetch_add(1, Ordering::Relaxed).max(1);
        let (tx, rx) = mpsc::unbounded_channel();
        let (close_tx, close_rx) = watch::channel(false);
        let mut inner = self.inner.lock().unwrap();
        inner.conns.insert(
            id,
            Conn {
                tx,
                close: close_tx,
                room_id: None,
                session_id: None,
                participant_id: None,
                awaiting_pong: false,
                last_ping: None,
                rate_start: Instant::now(),
                rate_count: 0,
            },
        );
        (id, rx, close_rx)
    }

    pub fn connection_count(&self) -> usize {
        self.inner.lock().unwrap().conns.len()
    }

    fn send_text(&self, conn_id: u64, text: String) {
        let inner = self.inner.lock().unwrap();
        if let Some(conn) = inner.conns.get(&conn_id) {
            let _ = conn.tx.send(Message::Text(text.into()));
        }
    }

    fn send_to(&self, conn_id: u64, message: &Value) {
        self.send_text(conn_id, message.to_string());
    }

    fn broadcast(&self, room_id: u32, message: &Value, exclude: Option<u64>) {
        let text = message.to_string();
        let inner = self.inner.lock().unwrap();
        for (id, conn) in &inner.conns {
            if conn.room_id == Some(room_id) && Some(*id) != exclude {
                let _ = conn.tx.send(Message::Text(text.clone().into()));
            }
        }
    }

    pub fn send_error_public(&self, conn_id: u64, code: &str, message: &str) {
        self.send_error(conn_id, code, message);
    }

    fn send_error(&self, conn_id: u64, code: &str, message: &str) {
        self.send_to(
            conn_id,
            &json!({
                "type": "error",
                "payload": { "code": code, "message": message },
            }),
        );
    }

    fn membership(&self, conn_id: u64) -> Option<(u32, String, u64)> {
        let inner = self.inner.lock().unwrap();
        let conn = inner.conns.get(&conn_id)?;
        Some((
            conn.room_id?,
            conn.session_id.clone()?,
            conn.participant_id?,
        ))
    }

    fn is_host(&self, room_id: u32, session_id: &str) -> bool {
        self.rooms
            .room_by_id(room_id)
            .map(|room| room.creator_session_id == session_id)
            .unwrap_or(false)
    }

    fn require_host(&self, conn_id: u64) -> Option<u32> {
        let (room_id, session_id, _) = match self.membership(conn_id) {
            Some(value) => value,
            None => {
                self.send_error(conn_id, "NOT_IN_ROOM", "Você não está em uma sala");
                return None;
            }
        };
        if !self.is_host(room_id, &session_id) {
            self.send_error(conn_id, "NOT_HOST", "Só o host pode fazer isso");
            return None;
        }
        Some(room_id)
    }

    fn target_conn(&self, room_id: u32, session_id: &str) -> Option<u64> {
        let inner = self.inner.lock().unwrap();
        inner
            .conns
            .iter()
            .find(|(_, conn)| {
                conn.room_id == Some(room_id) && conn.session_id.as_deref() == Some(session_id)
            })
            .map(|(id, _)| *id)
    }

    fn check_rate(&self, conn_id: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(conn) = inner.conns.get_mut(&conn_id) else {
            return false;
        };
        if conn.rate_start.elapsed() >= RATE_LIMIT_WINDOW {
            conn.rate_start = Instant::now();
            conn.rate_count = 0;
        }
        conn.rate_count += 1;
        conn.rate_count <= RATE_LIMIT_MESSAGES
    }

    pub fn handle_message(self: &Arc<Self>, conn_id: u64, text: &str, expected_session: &str) {
        if text.len() > MAX_WS_MESSAGE_BYTES {
            self.send_error(conn_id, "MESSAGE_TOO_LARGE", "Mensagem muito grande");
            return;
        }
        if !self.check_rate(conn_id) {
            self.send_error(conn_id, "RATE_LIMITED", "Muitas ações em pouco tempo");
            return;
        }
        let data: Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(_) => {
                self.send_error(conn_id, "INVALID_JSON", "Mensagem inválida");
                return;
            }
        };
        let message_type = data.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = data.get("payload").cloned().unwrap_or_else(|| json!({}));
        if !payload.is_object() {
            self.send_error(conn_id, "INVALID_PAYLOAD", "Mensagem inválida");
            return;
        }

        match message_type {
            "join" => self.handle_join(conn_id, expected_session, &payload),
            "leave" => self.handle_leave(conn_id),
            "offer" | "answer" | "ice-candidate" => {
                self.handle_signaling(conn_id, message_type, &payload)
            }
            "media-state" => self.handle_media_state(conn_id, payload),
            "composition" => self.handle_composition(conn_id, payload),
            "ping" => self.send_to(
                conn_id,
                &json!({"type": "pong", "payload": {"timestamp": util::now_secs()}}),
            ),
            "pong" => {
                if let Some(conn) = self.inner.lock().unwrap().conns.get_mut(&conn_id) {
                    conn.awaiting_pong = false;
                }
            }
            "get-participants" => self.handle_get_participants(conn_id),
            "chat-message" => self.handle_chat(conn_id, &payload),
            "profile-update" => self.handle_profile(conn_id, &payload),
            "self-mute" => self.handle_self_mute(conn_id, &payload),
            "admin-mute" => self.handle_admin_mute(conn_id, &payload),
            "admin-camera" => self.handle_admin_camera(conn_id, &payload),
            "admin-kick" => self.handle_admin_kick(conn_id, &payload),
            "admin-lock" => self.handle_admin_lock(conn_id, &payload),
            "admin-mute-all" => self.handle_admin_mute_all(conn_id),
            "transfer-host" => self.handle_transfer_host(conn_id, &payload),
            "rename-room" => self.handle_rename(conn_id, &payload),
            _ => self.send_error(conn_id, "UNKNOWN_TYPE", "Mensagem não suportada"),
        }
    }

    fn handle_join(&self, conn_id: u64, expected_session: &str, payload: &Value) {
        let already_joined = {
            let inner = self.inner.lock().unwrap();
            match inner.conns.get(&conn_id) {
                Some(conn) => conn.room_id.is_some(),
                None => return,
            }
        };
        if already_joined {
            self.send_error(
                conn_id,
                "ALREADY_JOINED",
                "Esta conexão já está em uma sala",
            );
            return;
        }

        let room_code = payload
            .get("room_code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_uppercase();
        let session_id = payload
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if room_code.is_empty()
            || !util::valid_session_id(&session_id)
            || session_id != expected_session
        {
            self.send_error(
                conn_id,
                "INVALID_PAYLOAD",
                "Não foi possível entrar na sala",
            );
            return;
        }

        let room = match self.rooms.room_by_code(&room_code) {
            Some(room) => room,
            None => {
                self.send_error(conn_id, "ROOM_NOT_FOUND", "Sala não encontrada");
                return;
            }
        };
        let is_host = room.creator_session_id == session_id;
        let already_active = self
            .rooms
            .participant(room.id, &session_id)
            .map(|entry| entry.is_active)
            .unwrap_or(false);
        if !is_host && !already_active && !self.rooms.can_join(&room) {
            if room.is_locked {
                self.send_error(conn_id, "ROOM_LOCKED", "A sala está trancada");
            } else {
                self.send_error(conn_id, "ROOM_FULL", "A sala está cheia");
            }
            return;
        }

        let name = util::trim_chars(
            payload
                .get("display_name")
                .and_then(Value::as_str)
                .unwrap_or("Jogador"),
            20,
        );
        let display_name = if name.is_empty() {
            "Jogador".to_string()
        } else {
            name
        };
        let avatar = util::valid_avatar(payload.get("avatar_data"));
        let mut metadata = payload
            .get("metadata")
            .filter(|value| value.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        if let Value::Object(map) = &mut metadata {
            map.remove("mute_state");
            map.remove("mute_by");
        }

        let participant = match self.rooms.upsert_participant(
            room.id,
            &session_id,
            &display_name,
            avatar,
            metadata,
        ) {
            Some(participant) => participant,
            None => {
                self.send_error(conn_id, "ROOM_NOT_FOUND", "Sala não encontrada");
                return;
            }
        };
        let restored = participant.mute_state.clone();
        let mute_by = participant.mute_by.clone();
        self.rooms.update_metadata(
            room.id,
            &session_id,
            json!({
                "mute_state": restored,
                "mute_by": mute_by,
                "microphoneMuted": restored != MUTE_UNMUTED,
            }),
        );

        {
            let mut inner = self.inner.lock().unwrap();
            // A reloaded page opens a new socket for the same session. Only the
            // newest one can receive the room's messages, otherwise an offer
            // can be routed to a socket that is already gone.
            let superseded: Vec<u64> = inner
                .conns
                .iter()
                .filter(|(other, conn)| {
                    **other != conn_id
                        && conn.room_id == Some(room.id)
                        && conn.session_id.as_deref() == Some(session_id.as_str())
                })
                .map(|(other, _)| *other)
                .collect();
            for other in superseded {
                inner.conns.remove(&other);
            }
            let Some(conn) = inner.conns.get_mut(&conn_id) else {
                self.rooms.deactivate_participant(room.id, participant.id);
                return;
            };
            conn.room_id = Some(room.id);
            conn.session_id = Some(session_id.clone());
            conn.participant_id = Some(participant.id);
            inner.deletions.remove(&room.id);
        }

        let participants = self.rooms.active_participants(room.id);
        let public: Vec<Value> = participants.iter().map(Participant::to_json).collect();
        let joined_self = participants
            .iter()
            .find(|entry| entry.session_id == session_id)
            .cloned()
            .unwrap_or(participant);
        let count = participants.len();

        self.broadcast(
            room.id,
            &json!({
                "type": "participant-joined",
                "payload": joined_self.to_json(),
            }),
            Some(conn_id),
        );

        let mute_seq = self
            .inner
            .lock()
            .unwrap()
            .mute_seq
            .get(&room.id)
            .copied()
            .unwrap_or(0);
        self.send_to(
            conn_id,
            &json!({
                "type": "joined",
                "payload": {
                    "room": room.to_json(count),
                    "participant": joined_self.to_json(),
                    "participants": public,
                    "webrtc_config": webrtc_config(),
                    "is_host": is_host,
                    "creator_session_id": room.creator_session_id,
                    "is_locked": room.is_locked,
                    "room_created_at_ms": room.created_at * 1000,
                    "server_time_ms": util::now_ms(),
                    "mute_state": joined_self.mute_state,
                    "mute_by": joined_self.mute_by,
                    "mute_seq": mute_seq,
                },
            }),
        );
    }

    fn handle_leave(self: &Arc<Self>, conn_id: u64) {
        self.cleanup_membership(conn_id, false);
        self.send_to(conn_id, &json!({"type": "left", "payload": {}}));
    }

    fn handle_signaling(&self, conn_id: u64, message_type: &str, payload: &Value) {
        let Some((room_id, session_id, participant_id)) = self.membership(conn_id) else {
            self.send_error(conn_id, "NOT_IN_ROOM", "Você não está em uma sala");
            return;
        };
        let data = payload.get("data").cloned().unwrap_or(Value::Null);
        let target = payload
            .get("target_session_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        let target_conn = match self.target_conn(room_id, target) {
            Some(conn) => conn,
            None => {
                self.send_error(conn_id, "TARGET_NOT_FOUND", "Participante não encontrado");
                return;
            }
        };
        self.send_to(
            target_conn,
            &json!({
                "type": message_type,
                "payload": {
                    "from_session_id": session_id,
                    "from_participant_id": participant_id,
                    "data": data.clone(),
                },
            }),
        );
    }

    fn handle_media_state(&self, conn_id: u64, mut payload: Value) {
        let Some((room_id, session_id, participant_id)) = self.membership(conn_id) else {
            return;
        };
        let Some(participant) = self.rooms.participant(room_id, &session_id) else {
            return;
        };
        if let Value::Object(map) = &mut payload {
            map.insert(
                "microphoneMuted".to_string(),
                Value::Bool(participant.mute_state != MUTE_UNMUTED),
            );
            map.insert(
                "mute_state".to_string(),
                Value::String(participant.mute_state.clone()),
            );
            map.insert(
                "mute_by".to_string(),
                participant
                    .mute_by
                    .clone()
                    .map(Value::String)
                    .unwrap_or(Value::Null),
            );
        }
        self.rooms
            .update_metadata(room_id, &session_id, payload.clone());
        self.broadcast(
            room_id,
            &json!({
                "type": "media-state-changed",
                "payload": {
                    "participant_id": participant_id,
                    "session_id": session_id,
                    "state": payload,
                },
            }),
            Some(conn_id),
        );
    }

    fn handle_composition(&self, conn_id: u64, payload: Value) {
        let Some((room_id, session_id, participant_id)) = self.membership(conn_id) else {
            return;
        };
        self.broadcast(
            room_id,
            &json!({
                "type": "composition-changed",
                "payload": {
                    "participant_id": participant_id,
                    "session_id": session_id,
                    "composition": payload,
                },
            }),
            Some(conn_id),
        );
    }

    fn handle_get_participants(&self, conn_id: u64) {
        let Some((room_id, _, _)) = self.membership(conn_id) else {
            self.send_error(conn_id, "NOT_IN_ROOM", "Você não está em uma sala");
            return;
        };
        let participants: Vec<Value> = self
            .rooms
            .active_participants(room_id)
            .iter()
            .map(Participant::to_json)
            .collect();
        self.send_to(
            conn_id,
            &json!({"type": "participants-list", "payload": {"participants": participants}}),
        );
    }

    fn handle_chat(&self, conn_id: u64, payload: &Value) {
        let Some((room_id, session_id, participant_id)) = self.membership(conn_id) else {
            self.send_error(conn_id, "NOT_IN_ROOM", "Você não está em uma sala");
            return;
        };
        let message = payload
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if message.is_empty() {
            self.send_error(conn_id, "EMPTY_MESSAGE", "Digite uma mensagem");
            return;
        }
        if message.chars().count() > crate::config::MAX_CHAT_CHARS {
            self.send_error(conn_id, "MESSAGE_TOO_LONG", "Mensagem muito longa");
            return;
        }
        let participant = self.rooms.participant(room_id, &session_id);
        let (name, avatar) = participant
            .map(|entry| (entry.display_name, entry.avatar_data))
            .unwrap_or_else(|| ("Jogador".to_string(), None));
        self.broadcast(
            room_id,
            &json!({
                "type": "chat-message",
                "payload": {
                    "from_session_id": session_id,
                    "from_participant_id": participant_id,
                    "display_name": name,
                    "avatar_data": avatar,
                    "message": message,
                    "timestamp": util::now_secs(),
                },
            }),
            Some(conn_id),
        );
    }

    fn handle_profile(&self, conn_id: u64, payload: &Value) {
        let Some((room_id, session_id, participant_id)) = self.membership(conn_id) else {
            self.send_error(conn_id, "NOT_IN_ROOM", "Você não está em uma sala");
            return;
        };
        let name = payload
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if name.is_empty() || name.chars().count() > 20 {
            self.send_error(conn_id, "INVALID_NAME", "Nome inválido");
            return;
        }
        let existing = self.rooms.participant(room_id, &session_id);
        let mut avatar = util::valid_avatar(payload.get("avatar_data"));
        if avatar.is_none() {
            avatar = existing
                .as_ref()
                .and_then(|entry| entry.avatar_data.clone());
        }
        let Some(updated) = self
            .rooms
            .update_profile(room_id, &session_id, name, avatar.clone())
        else {
            return;
        };
        self.broadcast(
            room_id,
            &json!({
                "type": "profile-updated",
                "payload": {
                    "participant_id": participant_id,
                    "session_id": session_id,
                    "display_name": updated.display_name,
                    "avatar_data": avatar,
                },
            }),
            Some(conn_id),
        );
    }

    fn handle_self_mute(&self, conn_id: u64, payload: &Value) {
        let Some((room_id, session_id, _)) = self.membership(conn_id) else {
            self.send_error(conn_id, "NOT_IN_ROOM", "Você não está em uma sala");
            return;
        };
        let muted = payload
            .get("muted")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let action = if muted { "mute-self" } else { "unmute-self" };
        let host = self.is_host(room_id, &session_id);
        let result = self.transition(room_id, &session_id, action, &session_id, host);
        self.finish_mute(conn_id, room_id, &session_id, result, "self");
    }

    fn handle_admin_mute(&self, conn_id: u64, payload: &Value) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let target = payload
            .get("target_session_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if target.is_empty() {
            self.send_error(conn_id, "INVALID_PAYLOAD", "Participante não encontrado");
            return;
        }
        let Some(target_conn) = self.target_conn(room_id, target) else {
            self.send_error(conn_id, "TARGET_LEFT", "O participante saiu da sala");
            return;
        };
        let _ = target_conn;
        let muted = payload
            .get("muted")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let Some((_, actor_session, _)) = self.membership(conn_id) else {
            return;
        };
        let action = if muted { "host-mute" } else { "host-unmute" };
        let result = self.transition(room_id, target, action, &actor_session, true);
        self.finish_mute(conn_id, room_id, target, result, "host");
    }

    fn finish_mute(
        &self,
        conn_id: u64,
        room_id: u32,
        target_session: &str,
        result: MuteResult,
        cause: &str,
    ) {
        match result {
            MuteResult::Allow { state, by, changed } => {
                if changed {
                    let seq = self.next_mute_seq(room_id);
                    let payload = json!({
                        "session_id": target_session,
                        "state": state,
                        "by": by,
                        "cause": cause,
                        "seq": seq,
                    });
                    self.broadcast(
                        room_id,
                        &json!({"type": "mute-state", "payload": payload}),
                        None,
                    );
                } else {
                    self.send_mute_sync(conn_id, room_id, target_session, &state, by);
                }
            }
            MuteResult::Reject { code, message } => {
                self.send_error(conn_id, code, message);
                if let Some(participant) = self.rooms.participant(room_id, target_session) {
                    self.send_mute_sync(
                        conn_id,
                        room_id,
                        target_session,
                        &participant.mute_state,
                        participant.mute_by,
                    );
                }
            }
        }
    }

    fn send_mute_sync(
        &self,
        conn_id: u64,
        room_id: u32,
        session_id: &str,
        state: &str,
        by: Option<String>,
    ) {
        let seq = self
            .inner
            .lock()
            .unwrap()
            .mute_seq
            .get(&room_id)
            .copied()
            .unwrap_or(0);
        self.send_to(
            conn_id,
            &json!({
                "type": "mute-state",
                "payload": {
                    "session_id": session_id,
                    "state": state,
                    "by": by,
                    "cause": "sync",
                    "seq": seq,
                },
            }),
        );
    }

    fn next_mute_seq(&self, room_id: u32) -> u64 {
        let mut inner = self.inner.lock().unwrap();
        let entry = inner.mute_seq.entry(room_id).or_insert(0);
        *entry += 1;
        *entry
    }

    fn transition(
        &self,
        room_id: u32,
        target_session: &str,
        action: &str,
        actor_session: &str,
        actor_is_host: bool,
    ) -> MuteResult {
        let participant = self.rooms.participant(room_id, target_session);
        let current = participant
            .as_ref()
            .map(|entry| entry.mute_state.clone())
            .unwrap_or_else(|| MUTE_UNMUTED.to_string());
        let current_by = participant.as_ref().and_then(|entry| entry.mute_by.clone());
        let is_self = actor_session == target_session;

        match action {
            "mute-self" | "unmute-self" => {
                if !is_self {
                    return MuteResult::Reject {
                        code: "NOT_SELF",
                        message: "Só o próprio participante pode mudar o microfone",
                    };
                }
            }
            "host-mute" | "host-unmute" => {
                if !actor_is_host {
                    return MuteResult::Reject {
                        code: "NOT_HOST",
                        message: "Só o host pode fazer isso",
                    };
                }
            }
            _ => {
                return MuteResult::Reject {
                    code: "INVALID_ACTION",
                    message: "Ação inválida",
                }
            }
        }

        let mut state = current.clone();
        let mut by = current_by;
        match action {
            "mute-self" => {
                if current == MUTE_UNMUTED {
                    state = MUTE_SELF.to_string();
                    by = Some(actor_session.to_string());
                }
            }
            "unmute-self" => {
                state = MUTE_UNMUTED.to_string();
                by = None;
            }
            "host-mute" => {
                if current == MUTE_SELF {
                    return MuteResult::Reject {
                        code: "SELF_MUTED",
                        message: "Ação não permitida",
                    };
                }
                if current == MUTE_UNMUTED {
                    state = MUTE_HOST.to_string();
                    by = Some(actor_session.to_string());
                }
            }
            "host-unmute" => {
                if current == MUTE_SELF {
                    return MuteResult::Reject {
                        code: "SELF_MUTED",
                        message: "Ação não permitida",
                    };
                }
                if current == MUTE_HOST {
                    state = MUTE_UNMUTED.to_string();
                    by = None;
                }
            }
            _ => {}
        }

        let changed = state != current;
        if changed {
            self.rooms
                .set_mute_state(room_id, target_session, &state, by.as_deref());
        }
        MuteResult::Allow { state, by, changed }
    }

    fn handle_admin_camera(&self, conn_id: u64, payload: &Value) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let target = payload
            .get("target_session_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if target.is_empty() {
            self.send_error(conn_id, "INVALID_PAYLOAD", "Participante não encontrado");
            return;
        }
        let Some(target_conn) = self.target_conn(room_id, target) else {
            self.send_error(conn_id, "TARGET_LEFT", "O participante saiu da sala");
            return;
        };
        self.send_to(
            target_conn,
            &json!({"type": "admin-camera-off", "payload": {}}),
        );
        self.broadcast(
            room_id,
            &json!({"type": "admin-camera-off", "payload": {"session_id": target}}),
            Some(target_conn),
        );
    }

    fn handle_admin_kick(self: &Arc<Self>, conn_id: u64, payload: &Value) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let target = payload
            .get("target_session_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if target.is_empty() {
            self.send_error(conn_id, "INVALID_PAYLOAD", "Participante não encontrado");
            return;
        }
        let Some(target_conn) = self.target_conn(room_id, target) else {
            self.send_error(conn_id, "TARGET_LEFT", "O participante saiu da sala");
            return;
        };
        let Some((_, actor_session, _)) = self.membership(conn_id) else {
            return;
        };
        self.send_to(
            target_conn,
            &json!({"type": "kicked", "payload": {"by": actor_session}}),
        );
        let close = self
            .inner
            .lock()
            .unwrap()
            .conns
            .get(&target_conn)
            .map(|conn| conn.close.clone());
        if let Some(close) = close {
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let _ = close.send(true);
            });
        }
    }

    fn handle_admin_lock(&self, conn_id: u64, payload: &Value) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let locked = payload
            .get("locked")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if self.rooms.set_locked(room_id, locked).is_none() {
            self.send_error(conn_id, "SERVER_ERROR", "Não foi possível atualizar a sala");
            return;
        }
        self.broadcast(
            room_id,
            &json!({"type": "room-lock", "payload": {"locked": locked}}),
            None,
        );
    }

    fn handle_admin_mute_all(&self, conn_id: u64) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let Some((_, host_session, _)) = self.membership(conn_id) else {
            return;
        };
        let targets: Vec<String> = self
            .rooms
            .active_participants(room_id)
            .into_iter()
            .map(|participant| participant.session_id)
            .filter(|session| session != &host_session)
            .collect();
        let mut muted = 0u32;
        for target in targets {
            let result = self.transition(room_id, &target, "host-mute", &host_session, true);
            if let MuteResult::Allow {
                state,
                by,
                changed: true,
            } = result
            {
                let seq = self.next_mute_seq(room_id);
                self.broadcast(
                    room_id,
                    &json!({
                        "type": "mute-state",
                        "payload": {
                            "session_id": target,
                            "state": state,
                            "by": by,
                            "cause": "host",
                            "seq": seq,
                        },
                    }),
                    None,
                );
                muted += 1;
            }
        }
        self.broadcast(
            room_id,
            &json!({
                "type": "admin-mute-all",
                "payload": {"by": host_session, "count": muted},
            }),
            None,
        );
    }

    fn handle_transfer_host(&self, conn_id: u64, payload: &Value) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let Some((_, from_session, _)) = self.membership(conn_id) else {
            return;
        };
        let target = payload
            .get("target_session_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if target.is_empty() || target == from_session {
            self.send_error(
                conn_id,
                "INVALID_TARGET",
                "Escolha outra pessoa para ser host",
            );
            return;
        }
        if self.target_conn(room_id, target).is_none() {
            self.send_error(conn_id, "TARGET_OFFLINE", "Essa pessoa não está na sala");
            return;
        }
        let Some(room) = self.rooms.set_creator(room_id, target) else {
            self.send_error(
                conn_id,
                "SERVER_ERROR",
                "Não foi possível transferir o host",
            );
            return;
        };
        let name = self
            .rooms
            .participant(room_id, target)
            .map(|participant| participant.display_name)
            .unwrap_or_default();
        self.broadcast(
            room_id,
            &json!({
                "type": "host-changed",
                "payload": {
                    "creator_session_id": room.creator_session_id,
                    "previous_session_id": from_session,
                    "display_name": name,
                },
            }),
            None,
        );
    }

    fn handle_rename(&self, conn_id: u64, payload: &Value) {
        let Some(room_id) = self.require_host(conn_id) else {
            return;
        };
        let raw = payload.get("name").and_then(Value::as_str).unwrap_or("");
        let name = util::trim_chars(&util::collapse_whitespace(raw), 100);
        if name.is_empty() {
            self.send_error(conn_id, "INVALID_NAME", "Digite um nome para a sala");
            return;
        }
        let Some((_, session_id, _)) = self.membership(conn_id) else {
            return;
        };
        let unchanged = self
            .rooms
            .room_by_id(room_id)
            .map(|room| room.name == name)
            .unwrap_or(false);
        if unchanged {
            self.send_to(
                conn_id,
                &json!({"type": "room-renamed", "payload": {"name": name}}),
            );
            return;
        }
        let Some(_room) = self.rooms.rename(room_id, &name) else {
            self.send_error(conn_id, "SERVER_ERROR", "Não foi possível renomear a sala");
            return;
        };
        self.broadcast(
            room_id,
            &json!({
                "type": "room-renamed",
                "payload": {"name": name, "by": session_id},
            }),
            None,
        );
    }

    fn cleanup_membership(self: &Arc<Self>, conn_id: u64, remove_conn: bool) {
        let membership;
        let duplicate;
        let room_empty;
        {
            let mut inner = self.inner.lock().unwrap();
            let Some(conn) = inner.conns.get_mut(&conn_id) else {
                return;
            };
            let Some(room_id) = conn.room_id else {
                if remove_conn {
                    inner.conns.remove(&conn_id);
                }
                return;
            };
            let session_id = conn.session_id.clone().unwrap_or_default();
            let participant_id = conn.participant_id.unwrap_or(0);
            conn.room_id = None;
            conn.session_id = None;
            conn.participant_id = None;
            if remove_conn {
                inner.conns.remove(&conn_id);
            }
            membership = (room_id, session_id, participant_id);
            duplicate = inner.conns.values().any(|other| {
                other.room_id == Some(room_id) && other.participant_id == Some(participant_id)
            });
            room_empty = !inner
                .conns
                .values()
                .any(|other| other.room_id == Some(room_id));
        }
        let (room_id, session_id, participant_id) = membership;
        if !duplicate {
            self.rooms.deactivate_participant(room_id, participant_id);
            self.broadcast(
                room_id,
                &json!({
                    "type": "participant-left",
                    "payload": {
                        "participant_id": participant_id,
                        "session_id": session_id,
                    },
                }),
                Some(conn_id),
            );
        }
        if room_empty {
            self.schedule_deletion(room_id);
        }
    }

    fn schedule_deletion(self: &Arc<Self>, room_id: u32) {
        let token = {
            let mut inner = self.inner.lock().unwrap();
            if inner
                .conns
                .values()
                .any(|conn| conn.room_id == Some(room_id))
            {
                return;
            }
            if inner.deletions.contains_key(&room_id) {
                return;
            }
            let token = inner.next_token;
            inner.next_token = inner.next_token.wrapping_add(1).max(1);
            inner.deletions.insert(room_id, token);
            token
        };
        let hub = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(ROOM_DELETION_GRACE_SECS)).await;
            hub.finalize_deletion(room_id, token);
        });
    }

    fn finalize_deletion(self: &Arc<Self>, room_id: u32, token: u64) {
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.deletions.get(&room_id).copied() != Some(token) {
                return;
            }
            if inner
                .conns
                .values()
                .any(|conn| conn.room_id == Some(room_id))
            {
                inner.deletions.remove(&room_id);
                return;
            }
            inner.deletions.remove(&room_id);
        }
        if self.rooms.delete_if_empty(room_id) {
            self.inner.lock().unwrap().mute_seq.remove(&room_id);
        } else {
            self.schedule_deletion(room_id);
        }
    }

    pub fn disconnect(self: &Arc<Self>, conn_id: u64) {
        self.cleanup_membership(conn_id, true);
    }

    pub async fn heartbeat_loop(self: Arc<Self>) {
        let mut ticker = tokio::time::interval(HEARTBEAT_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let mut closers = Vec::new();
            let mut pings = Vec::new();
            {
                let mut inner = self.inner.lock().unwrap();
                for conn in inner.conns.values_mut() {
                    if conn.awaiting_pong {
                        if conn
                            .last_ping
                            .map(|sent| sent.elapsed() > HEARTBEAT_TIMEOUT)
                            .unwrap_or(true)
                        {
                            closers.push(conn.close.clone());
                        }
                    } else {
                        conn.awaiting_pong = true;
                        conn.last_ping = Some(Instant::now());
                        pings.push((
                            conn.tx.clone(),
                            json!({"type": "ping", "payload": {"timestamp": util::now_secs()}})
                                .to_string(),
                        ));
                    }
                }
            }
            for (tx, text) in pings {
                let _ = tx.send(Message::Text(text.into()));
            }
            for close in closers {
                let _ = close.send(true);
            }
        }
    }
}

enum MuteResult {
    Allow {
        state: String,
        by: Option<String>,
        changed: bool,
    },
    Reject {
        code: &'static str,
        message: &'static str,
    },
}

pub fn webrtc_config() -> Value {
    json!({
        "iceServers": [
            {"urls": "stun:stun.l.google.com:19302"},
            {"urls": "stun:stun1.l.google.com:19302"},
            {"urls": "stun:stun2.l.google.com:19302"}
        ],
        "iceTransportPolicy": "all",
        "bundlePolicy": "max-bundle",
        "rtcpMuxPolicy": "require",
        "iceCandidatePoolSize": 10
    })
}

pub fn participant_public(participant: &Participant) -> Value {
    participant.to_json()
}

pub fn room_public(room: &RoomInfo, count: usize) -> Value {
    room.to_json(count)
}
