//! Short-lived browser sessions and CSRF tokens, persisted as JSON.
//!
//! The browser keeps only an opaque id in an HttpOnly cookie. Session data
//! survives an app restart so an open tab does not suddenly lose its CSRF
//! token, matching the previous PHP session behavior without a database.

use crate::config::{write_atomic, Paths, SESSION_LIFETIME_SECS};
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionData {
    /// Session identifier copied from the map key so HTTP handlers do not need
    /// to carry the cookie around separately.
    #[serde(default)]
    pub id: String,
    pub csrf: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub current_room_id: Option<u32>,
    #[serde(default)]
    pub last_seen: i64,
}

struct Inner {
    sessions: HashMap<String, SessionData>,
    dirty: bool,
}

pub struct SessionStore {
    inner: Mutex<Inner>,
    path: PathBuf,
}

impl SessionStore {
    pub fn load(paths: &Paths) -> Self {
        let mut sessions: HashMap<String, SessionData> = fs::read_to_string(&paths.sessions_file)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let now = util::now_secs();
        sessions.retain(|id, data| {
            util::valid_session_id(id)
                && !data.csrf.is_empty()
                && now - data.last_seen <= SESSION_LIFETIME_SECS
        });
        for (id, data) in sessions.iter_mut() {
            data.id = id.clone();
        }
        Self {
            inner: Mutex::new(Inner {
                sessions,
                dirty: false,
            }),
            path: paths.sessions_file.clone(),
        }
    }

    pub fn ensure(&self, cookie: Option<String>) -> (SessionData, bool) {
        let now = util::now_secs();
        let mut inner = self.inner.lock().unwrap();
        if let Some(id) = cookie.as_deref() {
            if util::valid_session_id(id) {
                if let Some(session) = inner.sessions.get_mut(id) {
                    if now - session.last_seen <= SESSION_LIFETIME_SECS {
                        session.last_seen = now;
                        let snapshot = session.clone();
                        inner.dirty = true;
                        return (snapshot, false);
                    }
                }
            }
        }

        let id = util::random_hex();
        let data = SessionData {
            id: id.clone(),
            csrf: format!("{}{}", util::random_hex(), util::random_hex()),
            display_name: None,
            avatar: None,
            current_room_id: None,
            last_seen: now,
        };
        inner.sessions.insert(id, data.clone());
        inner.dirty = true;
        (data, true)
    }

    pub fn get(&self, id: &str) -> Option<SessionData> {
        let inner = self.inner.lock().unwrap();
        inner.sessions.get(id).cloned()
    }

    pub fn validate_csrf(&self, id: &str, token: &str) -> bool {
        if token.is_empty() {
            return false;
        }
        let inner = self.inner.lock().unwrap();
        inner
            .sessions
            .get(id)
            .map(|session| {
                session.csrf.len() == token.len()
                    && session
                        .csrf
                        .bytes()
                        .zip(token.bytes())
                        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                        == 0
            })
            .unwrap_or(false)
    }

    pub fn set_display_name(&self, id: &str, name: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(session) = inner.sessions.get_mut(id) {
            session.display_name = Some(name.to_string());
            session.last_seen = util::now_secs();
            inner.dirty = true;
        }
    }

    pub fn set_avatar(&self, id: &str, avatar: Option<String>) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(session) = inner.sessions.get_mut(id) {
            session.avatar = avatar;
            session.last_seen = util::now_secs();
            inner.dirty = true;
        }
    }

    pub fn set_current_room(&self, id: &str, room_id: Option<u32>) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(session) = inner.sessions.get_mut(id) {
            session.current_room_id = room_id;
            session.last_seen = util::now_secs();
            inner.dirty = true;
        }
    }

    pub fn touch(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(session) = inner.sessions.get_mut(id) {
            session.last_seen = util::now_secs();
            inner.dirty = true;
        }
    }

    pub fn destroy(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.sessions.remove(id);
        inner.dirty = true;
    }

    pub fn purge_expired(&self) -> usize {
        let now = util::now_secs();
        let mut inner = self.inner.lock().unwrap();
        let before = inner.sessions.len();
        inner
            .sessions
            .retain(|_, session| now - session.last_seen <= SESSION_LIFETIME_SECS);
        let removed = before - inner.sessions.len();
        if removed > 0 {
            inner.dirty = true;
        }
        removed
    }

    pub fn save_if_dirty(&self) -> bool {
        let snapshot = {
            let mut inner = self.inner.lock().unwrap();
            if !inner.dirty {
                return false;
            }
            let snapshot = serde_json::to_vec(&inner.sessions).unwrap_or_default();
            inner.dirty = false;
            snapshot
        };
        if snapshot.is_empty() {
            return false;
        }
        match write_atomic(&self.path, &snapshot) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!("não foi possível gravar sessões: {}", error);
                self.inner.lock().unwrap().dirty = true;
                false
            }
        }
    }

    pub fn save_now(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Ok(snapshot) = serde_json::to_vec(&inner.sessions) {
            if write_atomic(&self.path, &snapshot).is_ok() {
                inner.dirty = false;
            }
        }
    }
}

/// A tiny helper used by background tasks to keep expensive disk writes off
/// the request path.
pub struct SaveFlag(pub AtomicBool);

impl Default for SaveFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl SaveFlag {
    pub fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub fn mark(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::Relaxed)
    }
}
