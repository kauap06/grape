//! Per-browser preferences mirrored from localStorage.
//!
//! Keys are random HttpOnly cookie values and carry no identity. The server
//! stores a bounded JSON document per browser so settings survive cache
//! clearing and session expiration, exactly as the old user_preferences table
//! did, without MariaDB.

use crate::config::{write_atomic, Paths};
use crate::util;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_PREF_BYTES: usize = 2 * 1024 * 1024;
const MAX_PREF_ENTRIES: usize = 5000;
const PREF_TTL_SECS: i64 = 400 * 24 * 60 * 60;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    data: Value,
    updated_at: i64,
}

struct Inner {
    entries: HashMap<String, Entry>,
    dirty: bool,
}

pub struct PreferencesStore {
    inner: Mutex<Inner>,
    path: PathBuf,
}

impl PreferencesStore {
    pub fn load(paths: &Paths) -> Self {
        let now = util::now_secs();
        let entries: HashMap<String, Entry> = fs::read_to_string(&paths.preferences_file)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let mut entries = entries;
        entries.retain(|key, entry| {
            util::valid_pref_key(key) && now - entry.updated_at <= PREF_TTL_SECS
        });
        Self {
            inner: Mutex::new(Inner {
                entries,
                dirty: false,
            }),
            path: paths.preferences_file.clone(),
        }
    }

    pub fn get(&self, key: &str) -> Value {
        let inner = self.inner.lock().unwrap();
        inner
            .entries
            .get(key)
            .map(|entry| entry.data.clone())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    pub fn save(&self, key: &str, data: Value) -> bool {
        if !util::valid_pref_key(key) || !data.is_object() {
            return false;
        }
        let encoded = serde_json::to_string(&data).unwrap_or_default();
        if encoded.len() > MAX_PREF_BYTES {
            return false;
        }
        let mut inner = self.inner.lock().unwrap();
        if inner.entries.len() >= MAX_PREF_ENTRIES && !inner.entries.contains_key(key) {
            if let Some(oldest) = inner
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.updated_at)
                .map(|(key, _)| key.clone())
            {
                inner.entries.remove(&oldest);
            }
        }
        inner.entries.insert(
            key.to_string(),
            Entry {
                data,
                updated_at: util::now_secs(),
            },
        );
        inner.dirty = true;
        true
    }

    pub fn forget(&self, key: &str) {
        let mut inner = self.inner.lock().unwrap();
        if inner.entries.remove(key).is_some() {
            inner.dirty = true;
        }
    }

    pub fn save_if_dirty(&self) -> bool {
        let snapshot = {
            let mut inner = self.inner.lock().unwrap();
            if !inner.dirty {
                return false;
            }
            let snapshot = serde_json::to_vec(&inner.entries).unwrap_or_default();
            inner.dirty = false;
            snapshot
        };
        if snapshot.is_empty() {
            return false;
        }
        match write_atomic(&self.path, &snapshot) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!("não foi possível gravar preferências: {}", error);
                self.inner.lock().unwrap().dirty = true;
                false
            }
        }
    }

    pub fn save_now(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Ok(snapshot) = serde_json::to_vec(&inner.entries) {
            if write_atomic(&self.path, &snapshot).is_ok() {
                inner.dirty = false;
            }
        }
    }
}
