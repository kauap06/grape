//! Persistent application settings and filesystem layout.
//!
//! Nothing here depends on PHP, XAMPP, MariaDB or an external web server. Data
//! lives under %LOCALAPPDATA%\GrapeData by default; GRAPE_DATA_DIR and the
//! --data-dir command-line flag allow a portable layout. The folder is kept
//! separate from the installer's %LOCALAPPDATA%\Grape so uninstalling the
//! program never touches rooms data or the HTTPS private key.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SESSION_LIFETIME_SECS: i64 = 7200;
pub const PREF_LIFETIME_SECS: i64 = 31_536_000;
pub const DEFAULT_HTTPS_PORT: u16 = 8443;
pub const DEFAULT_DISCOVERY_PORT: u16 = 45_873;
pub const DEFAULT_ROOM_LIMIT: u32 = 10;
pub const MAX_ROOM_LIMIT: u32 = 10;
pub const ROOM_DELETION_GRACE_SECS: u64 = 5;
pub const WS_PING_INTERVAL_MS: u64 = 25_000;
pub const WS_PING_TIMEOUT_MS: u64 = 10_000;
pub const MAX_WS_MESSAGE_BYTES: usize = 1_048_576;
pub const MAX_CHAT_CHARS: usize = 500;
pub const MAX_NAME_CHARS: usize = 100;

#[derive(Clone, Debug)]
pub struct Paths {
    pub data: PathBuf,
    pub certs: PathBuf,
    pub config_file: PathBuf,
    pub preferences_file: PathBuf,
    pub sessions_file: PathBuf,
}

impl Paths {
    pub fn resolve(override_dir: Option<&str>) -> Self {
        let data = if let Some(dir) = override_dir {
            PathBuf::from(dir)
        } else if let Ok(dir) = std::env::var("GRAPE_DATA_DIR") {
            PathBuf::from(dir)
        } else {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("GrapeData")
        };
        Self::from_data_dir(data)
    }

    pub fn from_data_dir(data: PathBuf) -> Self {
        let certs = data.join("certs");
        Self {
            config_file: data.join("config.json"),
            preferences_file: data.join("preferences.json"),
            sessions_file: data.join("sessions.json"),
            data,
            certs,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        fs::create_dir_all(&self.data)
            .with_context(|| format!("criar diretório de dados {}", self.data.display()))?;
        fs::create_dir_all(&self.certs)
            .with_context(|| format!("criar diretório de certificados {}", self.certs.display()))?;
        Ok(())
    }

    pub fn certificate_pem(&self) -> PathBuf {
        self.certs.join("grape-root.crt")
    }

    pub fn certificate_der(&self) -> PathBuf {
        self.certs.join("grape-root.cer")
    }

    pub fn ca_key_pem(&self) -> PathBuf {
        self.certs.join("grape-root.key")
    }

    pub fn server_cert_pem(&self) -> PathBuf {
        self.certs.join("server.crt")
    }

    pub fn server_key_pem(&self) -> PathBuf {
        self.certs.join("server.key")
    }
}

/// Preferences of an earlier build, which captured the screen in Rust.
///
/// The capture belongs to the browser now, so nothing here drives a share.
/// The block is kept so `config.json` written by version 3.0.0 and older still
/// loads without losing any other preference.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSettings {
    pub source: String,
    pub cursor: bool,
    pub method: String,
    pub encoder_mode: String,
    pub encoder: String,
    pub codec: String,
    pub quality: String,
    pub resolution: String,
    pub fps: u32,
    pub bitrate_kbps: u32,
}

impl Default for ScreenSettings {
    fn default() -> Self {
        Self {
            source: String::new(),
            cursor: true,
            method: "auto".to_string(),
            encoder_mode: "auto".to_string(),
            encoder: "auto".to_string(),
            codec: "h264".to_string(),
            quality: "balanced".to_string(),
            resolution: "1080p".to_string(),
            fps: 30,
            bitrate_kbps: 4000,
        }
    }
}

impl ScreenSettings {
    /// Trims the legacy values so a hand-edited file stays readable.
    /// Nothing in the app reads them anymore.
    pub fn sanitize(&mut self) -> bool {
        let before = format!("{self:?}");
        if self.method != "wgc" && self.method != "auto" {
            self.method = "auto".to_string();
        }
        if self.encoder_mode != "manual" {
            self.encoder_mode = "auto".to_string();
        }
        if self.encoder.is_empty() {
            self.encoder = "auto".to_string();
        }
        if self.codec != "h264" {
            self.codec = "h264".to_string();
        }
        if !matches!(
            self.quality.as_str(),
            "auto" | "sharp" | "balanced" | "light"
        ) {
            self.quality = "balanced".to_string();
        }
        if !matches!(
            self.resolution.as_str(),
            "source" | "2160p" | "1440p" | "1080p" | "720p" | "480p"
        ) {
            self.resolution = "1080p".to_string();
        }
        if !matches!(self.fps, 15 | 30 | 60) {
            self.fps = 30;
        }
        self.bitrate_kbps = self.bitrate_kbps.clamp(800, 20_000);
        before != format!("{self:?}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// IPv4 address the host deliberately chose for invitations and discovery.
    pub host_address: Option<String>,
    pub https_port: u16,
    pub discovery_port: u16,
    pub discovery_enabled: bool,
    pub debug: bool,
    /// Set after the Root CA was installed into CurrentUser\Root.
    pub ca_installed_thumbprint: Option<String>,
    /// Kept only so older configuration files still load (see `ScreenSettings`).
    pub screen: ScreenSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host_address: None,
            https_port: DEFAULT_HTTPS_PORT,
            discovery_port: DEFAULT_DISCOVERY_PORT,
            discovery_enabled: true,
            debug: false,
            ca_installed_thumbprint: None,
            screen: ScreenSettings::default(),
        }
    }
}

impl Settings {
    pub fn load(paths: &Paths) -> Self {
        match fs::read_to_string(&paths.config_file) {
            Ok(raw) => match serde_json::from_str::<Settings>(&raw) {
                Ok(mut settings) => {
                    if settings.https_port < 1024 {
                        settings.https_port = DEFAULT_HTTPS_PORT;
                    }
                    if settings.discovery_port < 1024 {
                        settings.discovery_port = DEFAULT_DISCOVERY_PORT;
                    }
                    settings
                }
                Err(error) => {
                    tracing::warn!("config.json inválido ({}); usando padrões", error);
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        let raw = serde_json::to_vec_pretty(self)?;
        write_atomic(&paths.config_file, &raw)
    }
}

pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("grape")
    ));
    fs::write(&tmp, contents).with_context(|| format!("gravar {}", tmp.display()))?;
    // Windows rejects rename onto an existing file; remove the previous copy
    // only after the new file is completely written.
    if path.exists() {
        fs::remove_file(path).with_context(|| format!("substituir {}", path.display()))?;
    }
    fs::rename(&tmp, path).with_context(|| format!("renomear {}", tmp.display()))?;
    Ok(())
}
