//! Screen sharing session: capture, encode once and fan out to every guest.
//!
//! One capture session and one encoder exist at a time. Each frame is encoded
//! exactly once and the resulting H.264 access units are multicast to every
//! native peer, so extra viewers never cost extra encoder work.

use crate::config::{Paths, ScreenSettings, Settings};
use crate::native::capture::{self, CaptureConfig, CaptureSession, CaptureSource, CapturedFrame};
use crate::native::encoder::{self, EncoderInfo, H264Encoder, HardwareInfo};
use crate::native::peer::{self, PeerConfig, ScreenPeer};
use rtc::peer_connection::transport::RTCIceCandidateInit;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};

/// Public state of the local screen share, mirrored to the room via signaling.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ShareStatus {
    pub active: bool,
    pub source_id: String,
    pub source_name: String,
    pub encoder: String,
    pub encoder_kind: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u64,
    /// Frames the capture produced, whether or not a guest was connected.
    pub captured: u64,
    pub error: Option<String>,
}

/// A running share: capture loop, encoder and peers.
pub struct Share {
    pub id: u64,
    pub source: CaptureSource,
    pub encoder: EncoderInfo,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub started_at: Instant,
    pub cursor: bool,
    pub stop_flag: Arc<AtomicBool>,
    pub frames: Arc<AtomicU64>,
    pub captured: Arc<AtomicU64>,
    pub error: Arc<Mutex<Option<String>>>,
    pub peers: Mutex<HashMap<String, Arc<ScreenPeer>>>,
    pub stats: Arc<Mutex<HashMap<String, peer::PeerStats>>>,
    /// UI/server messages that must travel over the host's own connection.
    pub outbound: Mutex<Outbox>,
}

/// UI and server messages queued for the host connection.
pub type Outbox = mpsc::UnboundedSender<Value>;

impl Share {
    /// Frames delivered per guest, used by the status route and the panel.
    pub fn stats_snapshot(&self) -> Vec<(String, u32)> {
        self.stats
            .lock()
            .map(|guard| {
                guard
                    .iter()
                    .map(|(session, stats)| (session.clone(), stats.value()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// True once the running share stopped delivering frames.
    pub fn finished(&self) -> bool {
        self.stop_flag.load(Ordering::Relaxed)
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    pub fn captured(&self) -> u64 {
        self.captured.load(Ordering::Relaxed)
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn status(&self) -> ShareStatus {
        ShareStatus {
            active: true,
            source_id: self.source.id.clone(),
            source_name: self.source.name.clone(),
            encoder: self.encoder.name.clone(),
            encoder_kind: self.encoder.kind.clone(),
            codec: self.codec.clone(),
            width: self.width,
            height: self.height,
            fps: self.fps,
            frames: self.frames(),
            captured: self.captured(),
            error: self.error(),
        }
    }

    /// Guests that currently have a native connection, with or without frames.
    pub fn peer_ids(&self) -> Vec<String> {
        self.peers
            .lock()
            .map(|guard| guard.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn peer_count(&self) -> usize {
        self.peers.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    pub fn peer(&self, session_id: &str) -> Option<Arc<ScreenPeer>> {
        self.peers
            .lock()
            .ok()
            .and_then(|guard| guard.get(session_id).cloned())
    }

    pub fn insert_peer(&self, peer: Arc<ScreenPeer>) {
        if let Ok(mut guard) = self.peers.lock() {
            guard.insert(peer.session_id.clone(), peer);
        }
    }

    pub fn remove_peer(&self, session_id: &str) -> Option<Arc<ScreenPeer>> {
        if let Ok(mut guard) = self.stats.lock() {
            guard.remove(session_id);
        }
        self.peers
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(session_id))
    }
}

/// Events the share loop needs from the room (guests joining or leaving).
#[derive(Clone, Debug)]
pub enum ShareEvent {
    /// A guest joined. The payload is forwarded to that guest verbatim.
    GuestJoined {
        session_id: String,
        envelope: Value,
    },
    GuestLeft {
        session_id: String,
    },
    RoomClosed,
}

fn event_channel() -> broadcast::Sender<ShareEvent> {
    // A broadcast channel lets every share subscribe on its own, so a share
    // started after another one ended still learns about guests joining.
    broadcast::channel(64).0
}

/// Owns the single screen share of this machine together with its settings.
pub struct ScreenManager {
    paths: Paths,
    settings: Mutex<ScreenSettings>,
    share: Mutex<Option<Arc<Share>>>,
    next_id: AtomicU64,
    events: broadcast::Sender<ShareEvent>,
}

impl ScreenManager {
    pub fn new(paths: Paths, settings: ScreenSettings) -> Self {
        Self {
            paths,
            settings: Mutex::new(settings),
            share: Mutex::new(None),
            next_id: AtomicU64::new(1),
            events: event_channel(),
        }
    }

    /// A manager isolated in the temp dir, used by the automated tests.
    #[doc(hidden)]
    pub fn for_test() -> Self {
        let root = std::env::temp_dir().join("grape-screen-tests");
        Self::new(
            crate::config::Paths::from_data_dir(root),
            ScreenSettings::default(),
        )
    }

    /// Subscribes the loop of a share that is starting.
    pub fn take_events(&self) -> broadcast::Receiver<ShareEvent> {
        self.events.subscribe()
    }

    pub fn emit(&self, event: ShareEvent) {
        // No listener means no running share; the event is simply dropped.
        let _ = self.events.send(event);
    }

    pub fn settings(&self) -> ScreenSettings {
        self.settings
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn share(&self) -> Option<Arc<Share>> {
        self.share.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn status(&self) -> ShareStatus {
        match self.share() {
            // A share that already stopped is reported as inactive while it
            // releases its resources, so the UI never shows a stale session.
            // The closing reason is kept so the UI can tell why it ended.
            Some(share) if share.finished() => ShareStatus {
                error: share.error(),
                ..ShareStatus::default()
            },
            Some(share) => share.status(),
            None => ShareStatus::default(),
        }
    }

    /// Settings plus the encoder/source that would actually be used.
    pub fn snapshot_json(
        &self,
        hardware: &HardwareInfo,
        sources: &[CaptureSource],
        preview_bytes: u64,
    ) -> Value {
        let settings = self.settings();
        let selected =
            encoder::choose_encoder(hardware, &settings.encoder_mode, &settings.encoder).ok();
        let source = capture::resolve_source(&settings.source);
        json!({
            "settings": settings,
            "detected": {
                "source": source.as_ref().map(|(item, _)| item),
                "source_fallback": source.as_ref().map(|(_, fallback)| *fallback).unwrap_or(false),
                "source_available": source.is_some(),
                "encoder": selected.map(|info| info.id.clone()),
            },
            "sources": sources,
            // The picker shows what each source looks like right now. A
            // window is brought to the front first, because a window can only
            // be captured while it is visible.
            "previews": previews(sources, preview_bytes),
            "hardware": hardware,
        })
    }

    /// Rewrites persisted choices that no longer exist on this machine.
    /// The share source is not one of them: it is chosen per share.
    pub fn validate(&self, hardware: &HardwareInfo) -> bool {
        let mut settings = self.settings();
        let mut changed = settings.sanitize();
        if settings.encoder_mode == "manual"
            && encoder::choose_encoder(hardware, "manual", &settings.encoder).is_err()
        {
            settings.encoder_mode = "auto".to_string();
            settings.encoder = "auto".to_string();
            changed = true;
        }
        if changed {
            self.store(settings.clone());
        }
        changed
    }

    /// Persists the screen preferences inside config.json.
    fn store(&self, settings: ScreenSettings) {
        if let Ok(mut guard) = self.settings.lock() {
            *guard = settings.clone();
        }
        let mut current = Settings::load(&self.paths);
        current.screen = settings.clone();
        if let Err(error) = current.save(&self.paths) {
            tracing::warn!("não foi possível salvar as preferências de tela: {error}");
        }
    }

    pub fn update(&self, patch: &Value, hardware: &HardwareInfo) -> Result<ScreenSettings, String> {
        let mut settings = self.settings();
        if let Some(value) = patch.get("cursor").and_then(Value::as_bool) {
            settings.cursor = value;
        }
        if let Some(value) = patch.get("method").and_then(Value::as_str) {
            if !matches!(value, "auto" | "wgc") {
                return Err("Método de captura inválido".to_string());
            }
            settings.method = value.to_string();
        }
        if let Some(value) = patch.get("encoder_mode").and_then(Value::as_str) {
            if !matches!(value, "auto" | "manual") {
                return Err("Modo de seleção inválido".to_string());
            }
            settings.encoder_mode = value.to_string();
        }
        if let Some(value) = patch.get("encoder").and_then(Value::as_str) {
            // A manual choice must be an encoder this machine really reports,
            // otherwise the share would fail only when the user clicks share.
            if value == "auto" {
                settings.encoder = value.to_string();
            } else {
                if !hardware.encoders.iter().any(|item| item.id == value) {
                    return Err("Encoder indisponível nesta máquina".to_string());
                }
                settings.encoder = value.to_string();
            }
        }
        if let Some(value) = patch.get("codec").and_then(Value::as_str) {
            if value != "h264" {
                return Err("Codec indisponível".to_string());
            }
            settings.codec = value.to_string();
        }
        if let Some(value) = patch.get("quality").and_then(Value::as_str) {
            settings.quality = value.to_string();
        }
        if let Some(value) = patch.get("resolution").and_then(Value::as_str) {
            settings.resolution = value.to_string();
        }
        if let Some(value) = patch.get("fps").and_then(Value::as_u64) {
            settings.fps = value as u32;
        }
        if let Some(value) = patch.get("bitrate") {
            if let Some(kbps) = value.as_u64() {
                settings.bitrate_kbps = kbps as u32;
            }
        }
        if let Some(value) = patch.get("bitrate_kbps").and_then(Value::as_u64) {
            settings.bitrate_kbps = value as u32;
        }
        settings.sanitize();
        self.store(settings.clone());
        Ok(settings)
    }
}

impl ScreenManager {
    /// Starts sharing, or replaces the source of the running share. Fails when
    /// the requested source or encoder is not usable on this machine.
    pub async fn start(
        &self,
        requested: Option<&str>,
        hardware: &HardwareInfo,
        outbound: Outbox,
    ) -> Result<Value, String> {
        // Starting again while a share is live is how the picker changes the
        // source: the previous capture is released before the new one starts.
        if let Some(current) = self.share() {
            current.stop_flag.store(true, Ordering::Relaxed);
            for _ in 0..40 {
                if capture::idle() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
        let settings = self.settings();
        // What to share is chosen right before each share, so the request is
        // only ever made explicit. The empty case still honours a source left
        // in config.json by an earlier version.
        let source_id = requested
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string())
            .unwrap_or_else(|| settings.source.clone());
        let (source, fallback) = match capture::resolve_source(&source_id) {
            Some(value) => value,
            None => return Err("Tela ou janela indisponível".to_string()),
        };
        let encoder_info =
            encoder::choose_encoder(hardware, &settings.encoder_mode, &settings.encoder)
                .map_err(|error| error.to_string())?
                .clone();
        let fps = settings.fps.clamp(15, 60);
        // A window reports a size that includes its invisible border, so the
        // first real frame decides the encode size instead.
        let probe = {
            let source = source.clone();
            let cursor = settings.cursor;
            let cap = resolution_cap(&settings);
            tokio::task::spawn_blocking(move || capture::probe_size(&source, cap, fps, cursor))
                .await
                .ok()
                .flatten()
        };
        let (width, height) = probe.unwrap_or_else(|| effective_size(&source, &settings));
        let bitrate = effective_bitrate(&settings, width, height);
        let interval = Duration::from_millis((1000 / fps.max(1)) as u64);

        let encode_info = encoder_info.clone();
        let encoder = std::thread::spawn(move || {
            let handle = encoder::EncoderHandle::new(&encode_info)?;
            handle.prepare(width, height, fps, bitrate)
        })
        .join()
        .map_err(|_| "Falha ao preparar o codificador".to_string())?
        .map_err(|error| error.to_string())?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let share = Arc::new(Share {
            id,
            source: source.clone(),
            encoder: encoder_info.clone(),
            codec: settings.codec.clone(),
            width,
            height,
            fps,
            started_at: Instant::now(),
            cursor: settings.cursor,
            stop_flag: Arc::new(AtomicBool::new(false)),
            frames: Arc::new(AtomicU64::new(0)),
            captured: Arc::new(AtomicU64::new(0)),
            error: Arc::new(Mutex::new(None)),
            peers: Mutex::new(HashMap::new()),
            stats: Arc::new(Mutex::new(HashMap::new())),
            outbound: Mutex::new(outbound),
        });
        if let Ok(mut guard) = self.share.lock() {
            *guard = Some(Arc::clone(&share));
        }
        let events_rx = self.take_events();
        tokio::spawn(run_share(
            Arc::clone(&share),
            encoder,
            encoder_info.clone(),
            interval,
            events_rx,
        ));
        Ok(json!({
            "source_id": source.id,
            "source_name": source.name,
            "fallback": fallback,
            "encoder": &encoder_info,
            "width": width,
            "height": height,
            "fps": fps,
            "bitrate": bitrate,
        }))
    }

    pub fn stop(&self) -> bool {
        let Some(share) = self.share() else {
            return false;
        };
        share.stop_flag.store(true, Ordering::Relaxed);
        true
    }
}

/// Lowers a source to the front so its preview shows what is behind the
/// picker. A window can only be captured while it is visible and on top.
fn raise_source(source: &CaptureSource) {
    if source.is_monitor() {
        return;
    }
    let handle = capture::source_handle(&source.id);
    if handle == 0 {
        return;
    }
    let window = HWND(handle as *mut std::ffi::c_void);
    // A minimized window has no content to capture, so bringing it forward
    // restores it first; the picker must show what the share would send.
    if unsafe { IsIconic(window).as_bool() } {
        let _ = unsafe { ShowWindow(window, SW_RESTORE) };
    }
    let _ = unsafe { SetForegroundWindow(window) };
}

/// One preview per source: a JPEG data URL, or the reason there is none.
/// Captures run one after another because a single session exists at a time.
/// While a share is running the pipeline belongs to it, so no preview is
/// taken; the picker still lists the sources so the host can switch between
/// them without the list going blank.
fn previews(sources: &[CaptureSource], max_bytes: u64) -> Value {
    let mut previews = serde_json::Map::new();
    if !capture::idle() {
        return Value::Object(previews);
    }
    for source in sources {
        raise_source(source);
        std::thread::sleep(Duration::from_millis(120));
        let entry = match crate::native::commands::preview_source(&source.id, max_bytes) {
            Ok(image) => json!({ "image": image }),
            Err(error) => json!({ "error": error }),
        };
        previews.insert(source.id.clone(), entry);
    }
    Value::Object(previews)
}

/// Long edge allowed by the chosen resolution profile; 0 means "source size".
pub fn resolution_cap(settings: &ScreenSettings) -> u32 {
    match settings.resolution.as_str() {
        "2160p" => 2160,
        "1440p" => 1440,
        "1080p" => 1080,
        "720p" => 720,
        "480p" => 480,
        _ => 0,
    }
}

/// Target encode size: the source itself or a capped long edge.
pub fn effective_size(source: &CaptureSource, settings: &ScreenSettings) -> (u32, u32) {
    let cap = resolution_cap(settings);
    let (width, height) = capture::encoded_size(source.width, source.height, cap);
    // Keep a few pixels of slack for tiny windows so the encoder stays legal.
    (width.max(2), height.max(2))
}

/// Bitrate used for the encoder, honouring the quality profile.
pub fn effective_bitrate(settings: &ScreenSettings, width: u32, height: u32) -> u32 {
    let base = u64::from(settings.bitrate_kbps.clamp(800, 20_000)) * 1000;
    let pixels = u64::from(width) * u64::from(height);
    let reference = 1920u64 * 1080;
    let scaled = if pixels >= reference {
        base
    } else {
        (base * pixels / reference).max(600_000)
    };
    let fps = u64::from(settings.fps.clamp(15, 60));
    let quality = match settings.quality.as_str() {
        "sharp" => 1.35,
        "light" => 0.7,
        _ => 1.0,
    };
    let value = (scaled as f64 * quality * (f64::from(fps as u32) / 30.0).max(0.6)) as u64;
    value.clamp(400_000, 40_000_000) as u32
}

/// Wraps a message the native peer sends to a guest's browser: the host session
/// is named so the guest can key its connection, and the SDP or ICE candidate
/// travels under `data`. The stream tag keeps it away from the audio and camera
/// peer connections.
pub fn screen_message(host_session: &str, message_type: &str, target: &str, data: Value) -> Value {
    json!({
        "type": message_type,
        "target": target,
        "payload": {
            "from_session_id": host_session,
            "stream": peer::STREAM_ID,
            "data": data,
        },
    })
}

/// Runs the whole share on a worker thread: Windows Graphics Capture keeps its
/// own message loop per source, so the capture session is created there too.
async fn run_share(
    share: Arc<Share>,
    encoder: H264Encoder,
    _info: EncoderInfo,
    interval: Duration,
    events_rx: broadcast::Receiver<ShareEvent>,
) {
    let source = share.source.clone();
    let size = share.width.max(share.height);
    let fps = share.fps;
    let cursor = share.cursor;
    let (frame_tx, mut frame_rx) = mpsc::channel::<CapturedFrame>(2);
    // Windows Graphics Capture runs its own message loop per source, so both
    // the session and the encoder live on one dedicated worker thread.
    let encoder = Arc::new(Mutex::new(encoder));
    let capture_encoder = Arc::clone(&encoder);
    let worker = std::thread::spawn(move || -> std::result::Result<(), String> {
        let session = match CaptureSession::start(
            &source,
            CaptureConfig {
                size,
                fps,
                cursor,
                with_image: false,
            },
        ) {
            Ok(value) => value,
            Err(error) => return Err(error.to_string()),
        };
        let encoder = capture_encoder;
        loop {
            if let Some(frame) = session.recv_latest(Duration::from_millis(80)) {
                if frame_tx.blocking_send(frame).is_err() {
                    break;
                }
            } else if session.was_closed() {
                // The window or monitor went away; the UI shows this reason.
                return Err(ShareError::SourceClosed.to_string());
            }
        }
        if let Ok(mut guard) = encoder.lock() {
            guard.close();
        }
        drop(session);
        Ok(())
    });
    let mut peers: HashMap<String, Arc<ScreenPeer>> = HashMap::new();
    // The guest keys its native connection by the host session id, so every
    // message the browser receives from this peer carries it.
    let mut host_session = String::new();
    let mut events_rx = events_rx;
    // Offers/answers for the native peers travel through the room over the
    // host's own WebSocket, exactly like the browser ones do.
    let mut outbox: Vec<Value> = Vec::new();
    let mut frame_count: u64 = 0;
    let mut first_units: Option<usize> = Some(0);
    let mut keyframe_pending = false;
    let mut finished = false;
    while !share.stop_flag.load(Ordering::Relaxed) {
        // Room events first so a guest that just joined gets its offer now.
        {
            while let Ok(event) = events_rx.try_recv() {
                match event {
                    ShareEvent::GuestJoined {
                        session_id,
                        envelope,
                    } => {
                        if let Some(host) = envelope.get("host_session_id").and_then(Value::as_str)
                        {
                            if !host.is_empty() {
                                host_session = host.to_string();
                            }
                        }
                        let local = attach_peer(&share, &session_id, &envelope).await;
                        if let Some((peer, offer)) = local {
                            peers.insert(session_id.clone(), peer);
                            keyframe_pending = true;
                            tracing::debug!("screen-offer preparado para {session_id}");
                            outbox.push(screen_message(
                                &host_session,
                                "screen-offer",
                                &session_id,
                                json!({
                                    "sdp": offer,
                                    "type": "offer",
                                    "stream": peer::STREAM_ID,
                                }),
                            ));
                        }
                    }
                    ShareEvent::GuestLeft { session_id } => {
                        if let Some(peer) = peers.remove(&session_id) {
                            peer.close().await;
                        }
                        share.remove_peer(&session_id);
                    }
                    ShareEvent::RoomClosed => finished = true,
                }
            }
        }
        // Candidates gathered by each native peer must reach its guest, or the
        // connection never leaves the "connecting" state.
        for peer in peers.values() {
            if let Ok(mut events) = peer.events_rx.try_lock() {
                while let Ok(message) = events.try_recv() {
                    match message.get("payload") {
                        Some(payload) => {
                            let kind = message
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("ice-candidate");
                            outbox.push(screen_message(
                                &host_session,
                                kind,
                                &peer.session_id,
                                payload.get("data").cloned().unwrap_or(Value::Null),
                            ));
                        }
                        None => outbox.push(message),
                    }
                }
            }
        }
        for message in outbox.drain(..) {
            if let Ok(sender) = share.outbound.lock() {
                let _ = sender.send(message);
            }
        }
        if finished {
            break;
        }
        let frame = match tokio::time::timeout(Duration::from_millis(150), frame_rx.recv()).await {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(_) => continue,
        };
        // A window resized after the share started delivers frames in a new
        // size; scaling keeps the encoder configuration and the bitrate stable.
        let frame = if (frame.width, frame.height) != (share.width, share.height) {
            if frame.width < 2 || frame.height < 2 {
                continue;
            }
            let nv12 = capture::scale_nv12(
                &frame.nv12,
                frame.width as usize,
                frame.height as usize,
                share.width as usize,
                share.height as usize,
            );
            CapturedFrame {
                nv12,
                width: share.width,
                height: share.height,
                bgra: Vec::new(),
            }
        } else {
            frame
        };
        let units = {
            let mut guard = match encoder.lock() {
                Ok(guard) => guard,
                Err(_) => break,
            };
            if keyframe_pending {
                guard.request_keyframe();
            }
            match guard.encode(&frame.nv12) {
                Ok(units) => units,
                Err(error) => {
                    log_share_error(&share, error.to_string());
                    break;
                }
            }
        };
        keyframe_pending = false;
        frame_count += 1;
        share.captured.fetch_add(1, Ordering::Relaxed);
        if let Some(slot) = first_units.as_mut() {
            if *slot == 0 && !units.is_empty() {
                *slot = units.iter().map(Vec::len).sum();
            }
        }
        if frame_count > 1 {
            if let Some(bytes) = first_units.take().filter(|bytes| *bytes > 0) {
                // The first encoded frame is logged so a real share is easy to
                // confirm from the app log.
                tracing::info!(
                    "primeiro quadro codificado: {}x{} @{}fps, {} bytes, encoder {}",
                    share.width,
                    share.height,
                    share.fps,
                    bytes,
                    share.encoder.name
                );
            }
        }
        if frame_count == 1 {
            tracing::info!(
                "compartilhamento nativo ativo: {}x{} @{}fps em {}",
                share.width,
                share.height,
                share.fps,
                share.encoder.name
            );
        }
        let targets: Vec<Arc<ScreenPeer>> = peers
            .values()
            .filter(|peer| peer.is_connected())
            .cloned()
            .collect();
        if targets.is_empty() {
            continue;
        }
        share.frames.fetch_add(1, Ordering::Relaxed);
        for (index, unit) in units.iter().enumerate() {
            for peer in &targets {
                if peer.send_access_unit(unit.clone(), interval).await && index == 0 {
                    if let Ok(mut guard) = share.stats.lock() {
                        guard.entry(peer.session_id.clone()).or_default().record();
                    }
                }
            }
        }
        // Every second of video starts on a keyframe so late viewers catch up.
        if frame_count % u64::from(share.fps.max(1)) == 0 {
            keyframe_pending = true;
        }
    }
    share.stop_flag.store(true, Ordering::Relaxed);
    let mut remaining: Vec<Arc<ScreenPeer>> = peers.drain().map(|(_, peer)| peer).collect();
    remaining.extend(
        share
            .peers
            .lock()
            .map(|mut guard| {
                let peers: Vec<Arc<ScreenPeer>> =
                    guard.drain().map(|(_, peer)| peer).collect::<Vec<_>>();
                peers
            })
            .unwrap_or_default(),
    );
    for peer in remaining {
        peer.close().await;
    }
    drop(frame_rx);
    match worker.join() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => log_share_error(&share, error),
        Err(_) => {}
    }
}

/// Errors that end a share with a message the user can read.
#[derive(Debug)]
pub enum ShareError {
    SourceClosed,
}

impl std::fmt::Display for ShareError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShareError::SourceClosed => formatter.write_str("A tela compartilhada foi fechada"),
        }
    }
}

fn log_share_error(share: &Share, message: String) {
    if let Ok(mut guard) = share.error.lock() {
        *guard = Some(message.clone());
    }
    tracing::warn!("compartilhamento de tela encerrado: {message}");
}

async fn attach_peer(
    share: &Share,
    session_id: &str,
    envelope: &Value,
) -> Option<(Arc<ScreenPeer>, String)> {
    if share
        .peers
        .lock()
        .map(|guard| guard.contains_key(session_id))
        .unwrap_or(true)
    {
        return None;
    }
    let config = PeerConfig::from_webrtc_config(envelope);
    match ScreenPeer::create(session_id.to_string(), &config).await {
        Ok((peer, offer)) => {
            let sdp = offer
                .get("sdp")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let peer = Arc::new(peer);
            share.insert_peer(Arc::clone(&peer));
            tracing::debug!("peer nativo criado para {session_id}");
            Some((peer, sdp))
        }
        Err(error) => {
            tracing::warn!("não foi possível criar o peer nativo para {session_id}: {error}");
            None
        }
    }
}

async fn apply_answer(share: &Share, session_id: &str, sdp: &str) {
    match share.peer(session_id) {
        Some(peer) => {
            if let Err(error) = peer.accept_answer(sdp).await {
                tracing::warn!("resposta SDP inválida de {session_id}: {error}");
            } else {
                tracing::debug!("resposta SDP aplicada para {session_id}");
            }
        }
        None => tracing::warn!("resposta SDP sem peer para {session_id}"),
    }
}

async fn apply_candidate(share: &Share, session_id: &str, data: &Value) {
    let Some(peer) = share.peer(session_id) else {
        return;
    };
    let init: RTCIceCandidateInit = match serde_json::from_value(data.clone()) {
        Ok(value) => value,
        Err(error) => {
            tracing::debug!("candidato ICE inválido: {error}");
            return;
        }
    };
    if let Err(error) = peer.add_ice_candidate(init).await {
        tracing::debug!("falha ao aceitar candidato ICE: {error}");
    }
}

impl ScreenManager {
    /// Detaches the native peer of a guest that left the room.
    pub async fn detach(&self, session_id: &str) {
        if let Some(share) = self.share() {
            if let Some(peer) = share.remove_peer(session_id) {
                peer.close().await;
            }
        }
    }
}

/// Public API used by the signaling hub and the HTTP routes.
impl ScreenManager {
    /// Forwards a guest answer or ICE candidate to the native peer.
    pub async fn handle_signal(&self, from_session: &str, message_type: &str, data: &Value) {
        let Some(share) = self.share() else {
            return;
        };
        match message_type {
            "answer" => {
                let sdp = data.get("sdp").and_then(Value::as_str).unwrap_or("");
                if !sdp.is_empty() {
                    apply_answer(&share, from_session, sdp).await;
                }
            }
            "ice-candidate" => apply_candidate(&share, from_session, data).await,
            _ => {}
        }
    }

    pub fn notify_joined(&self, session_id: &str, envelope: Value) {
        self.emit(ShareEvent::GuestJoined {
            session_id: session_id.to_string(),
            envelope,
        });
    }

    /// The room is gone, so capture stops and every peer is closed.
    pub fn emit_room_closed(&self) {
        self.emit(ShareEvent::RoomClosed);
    }

    pub fn notify_left(&self, session_id: &str) {
        self.emit(ShareEvent::GuestLeft {
            session_id: session_id.to_string(),
        });
    }
}
