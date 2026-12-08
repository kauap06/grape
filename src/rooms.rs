//! In-memory rooms and participants.
//!
//! The PHP version stored rooms in MariaDB. A Grape host only needs its own
//! rooms for the lifetime of the process, so a small synchronized map removes
//! the database without changing the API or the signaling semantics.

use crate::config::MAX_ROOM_LIMIT;
use crate::util;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Mutex;
use uuid::Uuid;

pub const CODE_PREFIX: char = 'G';
pub const CODE_LENGTH: usize = 12;
pub const CODE_PORT: u16 = 8443;
pub const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub const MUTE_UNMUTED: &str = "UNMUTED";
pub const MUTE_SELF: &str = "SELF_MUTED";
pub const MUTE_HOST: &str = "HOST_MUTED";

#[derive(Clone, Debug)]
pub struct Participant {
    pub id: u64,
    pub session_id: String,
    pub display_name: String,
    pub avatar_data: Option<String>,
    pub is_active: bool,
    pub metadata: Value,
    pub mute_state: String,
    pub mute_by: Option<String>,
    pub joined_at: i64,
}

impl Participant {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "session_id": self.session_id,
            "display_name": self.display_name,
            "avatar_data": self.avatar_data,
            "is_active": self.is_active,
            "metadata": self.metadata,
            "mute_state": self.mute_state,
            "mute_by": self.mute_by,
        })
    }
}

#[derive(Clone, Debug)]
pub struct RoomInfo {
    pub id: u32,
    pub name: String,
    pub invite_code: String,
    pub creator_session_id: String,
    pub max_participants: u32,
    pub settings: Value,
    pub created_at: i64,
    pub updated_at: i64,
    pub is_locked: bool,
    pub host_address: Option<String>,
    pub host_port: Option<u16>,
}

impl RoomInfo {
    pub fn to_json(&self, participant_count: usize) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "invite_code": self.invite_code,
            "creator_session_id": self.creator_session_id,
            "max_participants": self.max_participants,
            "settings": self.settings,
            "created_at": util::format_datetime(self.created_at),
            "updated_at": util::format_datetime(self.updated_at),
            "expires_at": Value::Null,
            "is_active": true,
            "is_locked": self.is_locked,
            "participant_count": participant_count,
        })
    }
}

struct Room {
    info: RoomInfo,
    participants: HashMap<String, Participant>,
    order: Vec<String>,
}

struct Inner {
    rooms: HashMap<u32, Room>,
    next_room_id: u32,
    next_participant_id: u64,
}

pub struct RoomStore {
    inner: Mutex<Inner>,
}

impl Default for RoomStore {
    fn default() -> Self {
        Self::new()
    }
}

impl RoomStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                rooms: HashMap::new(),
                next_room_id: 1,
                next_participant_id: 1,
            }),
        }
    }

    pub fn create_room(
        &self,
        name: &str,
        creator_session_id: &str,
        host_address: Option<Ipv4Addr>,
        max_participants: u32,
        settings: Value,
    ) -> RoomInfo {
        let max = max_participants.clamp(2, MAX_ROOM_LIMIT);
        let mut inner = self.inner.lock().unwrap();
        let invite_code = loop {
            let candidate = match host_address {
                Some(address) if is_shareable_ipv4(address) => {
                    encode_room_code(address, util::random_nonce_u16())
                }
                _ => random_legacy_code(),
            };
            if !inner
                .rooms
                .values()
                .any(|room| room.info.invite_code == candidate)
            {
                break candidate;
            }
        };
        let id = inner.next_room_id;
        inner.next_room_id = inner.next_room_id.wrapping_add(1).max(1);
        let now = util::now_secs();
        let info = RoomInfo {
            id,
            name: util::trim_chars(name, 100),
            invite_code,
            creator_session_id: creator_session_id.to_string(),
            max_participants: max,
            settings,
            created_at: now,
            updated_at: now,
            is_locked: false,
            host_address: host_address.map(|address| address.to_string()),
            host_port: host_address.map(|_| CODE_PORT),
        };
        inner.rooms.insert(
            id,
            Room {
                info: info.clone(),
                participants: HashMap::new(),
                order: Vec::new(),
            },
        );
        info
    }

    pub fn room_by_code(&self, code: &str) -> Option<RoomInfo> {
        let code = code.trim().to_uppercase();
        let inner = self.inner.lock().unwrap();
        inner
            .rooms
            .values()
            .find(|room| room.info.invite_code == code)
            .map(|room| room.info.clone())
    }

    pub fn room_by_id(&self, id: u32) -> Option<RoomInfo> {
        let inner = self.inner.lock().unwrap();
        inner.rooms.get(&id).map(|room| room.info.clone())
    }

    pub fn active_count(&self, room_id: u32) -> usize {
        let inner = self.inner.lock().unwrap();
        inner
            .rooms
            .get(&room_id)
            .map(|room| room.participants.values().filter(|p| p.is_active).count())
            .unwrap_or(0)
    }

    /// Room the session is currently participating in, if any.
    pub fn session_room(&self, session_id: &str) -> Option<RoomInfo> {
        let inner = self.inner.lock().unwrap();
        inner
            .rooms
            .values()
            .find(|room| {
                room.participants
                    .get(session_id)
                    .map(|entry| entry.is_active)
                    .unwrap_or(false)
            })
            .map(|room| room.info.clone())
    }

    pub fn participant(&self, room_id: u32, session_id: &str) -> Option<Participant> {
        let inner = self.inner.lock().unwrap();
        inner
            .rooms
            .get(&room_id)
            .and_then(|room| room.participants.get(session_id))
            .filter(|participant| participant.is_active)
            .cloned()
    }

    pub fn participant_by_id(&self, room_id: u32, participant_id: u64) -> Option<Participant> {
        let inner = self.inner.lock().unwrap();
        inner.rooms.get(&room_id).and_then(|room| {
            room.participants
                .values()
                .find(|participant| participant.id == participant_id)
                .cloned()
        })
    }

    pub fn upsert_participant(
        &self,
        room_id: u32,
        session_id: &str,
        display_name: &str,
        avatar_data: Option<String>,
        metadata: Value,
    ) -> Option<Participant> {
        let mut inner = self.inner.lock().unwrap();
        let Inner {
            rooms,
            next_participant_id,
            ..
        } = &mut *inner;
        let room = rooms.get_mut(&room_id)?;
        let now = util::now_secs();
        if let Some(existing) = room.participants.get_mut(session_id) {
            existing.is_active = true;
            existing.display_name = display_name.to_string();
            if avatar_data.is_some() {
                existing.avatar_data = avatar_data;
            }
            if let Value::Object(patch) = metadata {
                merge_metadata(&mut existing.metadata, patch);
            }
            existing.joined_at = now;
            return Some(existing.clone());
        }

        let id = *next_participant_id;
        *next_participant_id = next_participant_id.wrapping_add(1).max(1);
        let metadata = if metadata.is_object() {
            metadata
        } else {
            json!({})
        };
        let participant = Participant {
            id,
            session_id: session_id.to_string(),
            display_name: display_name.to_string(),
            avatar_data,
            is_active: true,
            metadata,
            mute_state: MUTE_UNMUTED.to_string(),
            mute_by: None,
            joined_at: now,
        };
        room.participants
            .insert(session_id.to_string(), participant.clone());
        room.order.push(session_id.to_string());
        Some(participant)
    }

    pub fn active_participants(&self, room_id: u32) -> Vec<Participant> {
        let inner = self.inner.lock().unwrap();
        match inner.rooms.get(&room_id) {
            Some(room) => room
                .order
                .iter()
                .filter_map(|session| room.participants.get(session))
                .filter(|participant| participant.is_active)
                .cloned()
                .collect(),
            None => Vec::new(),
        }
    }

    pub fn update_metadata(&self, room_id: u32, session_id: &str, patch: Value) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(participant) = inner
            .rooms
            .get_mut(&room_id)
            .and_then(|room| room.participants.get_mut(session_id))
        {
            if let Value::Object(patch) = patch {
                merge_metadata(&mut participant.metadata, patch);
            }
        }
    }

    pub fn update_profile(
        &self,
        room_id: u32,
        session_id: &str,
        display_name: &str,
        avatar_data: Option<String>,
    ) -> Option<Participant> {
        let mut inner = self.inner.lock().unwrap();
        let participant = inner
            .rooms
            .get_mut(&room_id)
            .and_then(|room| room.participants.get_mut(session_id))?;
        participant.display_name = display_name.to_string();
        if avatar_data.is_some() {
            participant.avatar_data = avatar_data;
        }
        Some(participant.clone())
    }

    pub fn set_mute_state(&self, room_id: u32, session_id: &str, state: &str, by: Option<&str>) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(participant) = inner
            .rooms
            .get_mut(&room_id)
            .and_then(|room| room.participants.get_mut(session_id))
        {
            participant.mute_state = state.to_string();
            participant.mute_by = by.map(str::to_string);
            if let Value::Object(metadata) = &mut participant.metadata {
                metadata.insert("mute_state".to_string(), Value::String(state.to_string()));
                metadata.insert(
                    "mute_by".to_string(),
                    by.map(|value| Value::String(value.to_string()))
                        .unwrap_or(Value::Null),
                );
                metadata.insert(
                    "microphoneMuted".to_string(),
                    Value::Bool(state != MUTE_UNMUTED),
                );
            }
        }
    }

    pub fn deactivate_participant(&self, room_id: u32, participant_id: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(room) = inner.rooms.get_mut(&room_id) {
            if let Some(participant) = room
                .participants
                .values_mut()
                .find(|participant| participant.id == participant_id)
            {
                participant.is_active = false;
            }
        }
    }

    pub fn deactivate_session(&self, session_id: &str) {
        let mut inner = self.inner.lock().unwrap();
        for room in inner.rooms.values_mut() {
            if let Some(participant) = room.participants.get_mut(session_id) {
                participant.is_active = false;
            }
        }
    }

    pub fn delete_room(&self, room_id: u32) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.rooms.remove(&room_id).is_some()
    }

    pub fn delete_if_empty(&self, room_id: u32) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let empty = inner
            .rooms
            .get(&room_id)
            .map(|room| !room.participants.values().any(|p| p.is_active))
            .unwrap_or(true);
        if empty {
            inner.rooms.remove(&room_id);
        }
        empty
    }

    pub fn delete_created_by(&self, session_id: &str) {
        let mut inner = self.inner.lock().unwrap();
        let ids: Vec<u32> = inner
            .rooms
            .values()
            .filter(|room| room.info.creator_session_id == session_id)
            .filter(|room| !room.participants.values().any(|p| p.is_active))
            .map(|room| room.info.id)
            .collect();
        for id in ids {
            inner.rooms.remove(&id);
        }
    }

    pub fn set_locked(&self, room_id: u32, locked: bool) -> Option<RoomInfo> {
        let mut inner = self.inner.lock().unwrap();
        let room = inner.rooms.get_mut(&room_id)?;
        room.info.is_locked = locked;
        room.info.updated_at = util::now_secs();
        Some(room.info.clone())
    }

    pub fn rename(&self, room_id: u32, name: &str) -> Option<RoomInfo> {
        let mut inner = self.inner.lock().unwrap();
        let room = inner.rooms.get_mut(&room_id)?;
        room.info.name = name.to_string();
        room.info.updated_at = util::now_secs();
        Some(room.info.clone())
    }

    pub fn set_creator(&self, room_id: u32, session_id: &str) -> Option<RoomInfo> {
        let mut inner = self.inner.lock().unwrap();
        let room = inner.rooms.get_mut(&room_id)?;
        room.info.creator_session_id = session_id.to_string();
        room.info.updated_at = util::now_secs();
        Some(room.info.clone())
    }

    pub fn can_join(&self, room: &RoomInfo) -> bool {
        !room.is_locked && self.active_count(room.id) < room.max_participants as usize
    }

    pub fn discoverable(&self, host_filter: Option<&str>) -> Vec<Value> {
        let inner = self.inner.lock().unwrap();
        let now = util::now_secs();
        let mut list: Vec<Value> = inner
            .rooms
            .values()
            .filter(|room| !room.info.is_locked)
            .filter(|room| {
                host_filter
                    .map(|host| room.info.host_address.as_deref() == Some(host))
                    .unwrap_or(true)
            })
            .filter(|room| {
                room.participants.values().any(|p| p.is_active) || now - room.info.created_at <= 45
            })
            .map(|room| {
                let participants = room.participants.values().filter(|p| p.is_active).count();
                json!({
                    "id": room.info.id,
                    "code": room.info.invite_code,
                    "name": room.info.name,
                    "host": room.info.host_address,
                    "port": room.info.host_port,
                    "scheme": "https",
                    "signalingPath": "/ws",
                    "participants": participants,
                    "maxParticipants": room.info.max_participants,
                    "lastSeenAt": util::now_ms(),
                    "expiresAt": util::now_ms() + 9000,
                    "source": "local",
                })
            })
            .collect();
        list.sort_by(|a, b| {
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
        });
        list
    }

    pub fn announceable(&self, host: &str) -> Vec<Value> {
        let inner = self.inner.lock().unwrap();
        let now = util::now_secs();
        inner
            .rooms
            .values()
            .filter(|room| room.info.host_address.as_deref() == Some(host))
            .filter(|room| !room.info.is_locked)
            .filter(|room| {
                room.participants.values().any(|p| p.is_active) || now - room.info.created_at <= 45
            })
            .take(32)
            .map(|room| {
                json!({
                    "id": room.info.id,
                    "code": room.info.invite_code,
                    "name": room.info.name,
                    "participants": room.participants.values().filter(|p| p.is_active).count(),
                    "maxParticipants": room.info.max_participants,
                })
            })
            .collect()
    }

    /// Rooms with no active participants, used by the janitor so a room that
    /// was created but never opened does not stay in memory forever.
    pub fn empty_rooms_older_than(&self, seconds: i64) -> Vec<u32> {
        let inner = self.inner.lock().unwrap();
        let now = util::now_secs();
        inner
            .rooms
            .values()
            .filter(|room| !room.participants.values().any(|p| p.is_active))
            .filter(|room| now - room.info.created_at > seconds)
            .map(|room| room.info.id)
            .collect()
    }

    pub fn remove_participant_sessions(&self, session_id: &str) {
        self.deactivate_session(session_id);
    }
}

fn merge_metadata(target: &mut Value, patch: Map<String, Value>) {
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    if let Value::Object(object) = target {
        for (key, value) in patch {
            object.insert(key, value);
        }
    }
}

pub fn is_shareable_ipv4(address: Ipv4Addr) -> bool {
    let [first, second, ..] = address.octets();
    !(first == 0 || first == 127 || first >= 224 || (first == 169 && second == 254))
}

fn checksum(ip: u32, nonce: u16) -> u32 {
    let bytes = [
        (ip >> 24) & 0xff,
        (ip >> 16) & 0xff,
        (ip >> 8) & 0xff,
        ip & 0xff,
        ((nonce >> 8) & 0xff) as u32,
        (nonce & 0xff) as u32,
    ];
    let mut check = 0u32;
    for (index, byte) in bytes.iter().enumerate() {
        check = (check * 33 + byte + index as u32) & 0x1f;
    }
    check
}

pub fn encode_room_code(address: Ipv4Addr, nonce: u16) -> String {
    let ip = u32::from(address);
    let check = checksum(ip, nonce);
    let value = ((ip as u64) << 23) | ((nonce as u64) << 7) | ((check as u64) << 2);
    let mut out = String::with_capacity(CODE_LENGTH);
    out.push(CODE_PREFIX);
    for index in (0..11).rev() {
        let symbol = ((value >> (index * 5)) & 0x1f) as usize;
        out.push(CODE_ALPHABET[symbol] as char);
    }
    out
}

/// Decodes an invitation code into the host IPv4 and the random nonce packed
/// into it. The HTTPS port is NOT part of the code; it always travels
/// alongside (`CODE_PORT`, or the port announced on discovery).
pub fn decode_room_code(code: &str) -> Option<(Ipv4Addr, u16)> {
    let code = code.trim().to_uppercase();
    if code.len() != CODE_LENGTH || !code.starts_with(CODE_PREFIX) {
        return None;
    }
    let payload = &code[1..];
    let mut value: u64 = 0;
    for byte in payload.bytes() {
        let index = CODE_ALPHABET.iter().position(|entry| *entry == byte)? as u64;
        value = (value << 5) | index;
    }
    if value & 0b11 != 0 {
        return None;
    }
    let check = ((value >> 2) & 0x1f) as u32;
    let nonce = ((value >> 7) & 0xffff) as u16;
    let ip = ((value >> 23) & 0xffff_ffff) as u32;
    if check != checksum(ip, nonce) {
        return None;
    }
    let address = Ipv4Addr::from(ip);
    if !is_shareable_ipv4(address) {
        return None;
    }
    Some((address, nonce))
}

pub fn random_legacy_code() -> String {
    (0..8)
        .map(|_| {
            let uuid = Uuid::new_v4();
            let byte = uuid.as_bytes()[0] as usize % CODE_ALPHABET.len();
            CODE_ALPHABET[byte] as char
        })
        .collect()
}

pub fn invite_url(code: &str, host: &str, port: u16) -> String {
    format!("https://{}:{}/room.php?code={}", host, port, code)
}
