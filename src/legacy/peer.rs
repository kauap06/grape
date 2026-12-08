//! One native WebRTC peer per remote participant for the screen track.
//!
//! The browser keeps its own RTCPeerConnection for microphone, camera and
//! chat. This second connection only carries the screen video encoded by
//! Media Foundation, so each captured frame is encoded exactly once and the
//! browser never has to capture or re-encode anything.

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use rtc::interceptor::Registry;
use rtc::media::Sample;
use rtc::media_stream::MediaStreamTrack;
use rtc::peer_connection::configuration::interceptor_registry::register_default_interceptors;
use rtc::peer_connection::configuration::media_engine::{MediaEngine, MIME_TYPE_H264};
use rtc::peer_connection::configuration::RTCConfigurationBuilder;
use rtc::peer_connection::sdp::RTCSessionDescription;
use rtc::peer_connection::transport::RTCIceCandidateInit;
use rtc::rtp_transceiver::rtp_sender::{
    RTCRtpCodec, RTCRtpCodecParameters, RTCRtpCodingParameters, RTCRtpEncodingParameters,
    RtpCodecKind,
};
use rtc::rtp_transceiver::PayloadType;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch, Mutex};
use webrtc::media_stream::track_local::static_sample::TrackLocalStaticSample;
use webrtc::media_stream::track_local::TrackLocal;
use webrtc::peer_connection::{
    PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCPeerConnectionState,
};
use webrtc::rtp_transceiver::RtpSender;

pub const STREAM_ID: &str = "grape-screen-stream";
pub const TRACK_ID: &str = "grape-screen-track";
const H264_PAYLOAD_TYPE: u8 = 102;
pub const H264_FMTP: &str =
    "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f";

/// Splits Annex-B H.264 into access units, separated by AUD NAL units.
pub fn split_access_units(data: &[u8]) -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    let limit = data.len().saturating_sub(4);
    for index in 0..limit {
        let start_code = data[index..index + 3] == [0, 0, 1]
            || (index + 4 <= data.len() && data[index..index + 4] == [0, 0, 0, 1]);
        if !start_code {
            continue;
        }
        let nal = if data[index..index + 3] == [0, 0, 1] {
            index + 3
        } else {
            index + 4
        };
        if nal < data.len() && data[nal] & 0x1f == 9 {
            starts.push(index);
        }
    }
    if starts.is_empty() {
        return if data.is_empty() {
            Vec::new()
        } else {
            vec![data.to_vec()]
        };
    }
    let mut units = Vec::with_capacity(starts.len());
    for (position, start) in starts.iter().enumerate() {
        let end = starts.get(position + 1).copied().unwrap_or(data.len());
        if end > *start {
            units.push(data[*start..end].to_vec());
        }
    }
    units
}

/// True when the access unit contains an IDR slice.
pub fn is_keyframe(unit: &[u8]) -> bool {
    let mut index = 0;
    while index + 3 < unit.len() {
        if unit[index..index + 3] == [0, 0, 1] {
            let nal = unit[index + 3] & 0x1f;
            if nal == 5 {
                return true;
            }
            index += 3;
        } else {
            index += 1;
        }
    }
    false
}

/// Configuration the server sends to a guest so it can answer the native offer.
#[derive(Clone, Debug)]
pub struct PeerConfig {
    pub ice_servers: Vec<String>,
}

impl PeerConfig {
    pub fn from_webrtc_config(value: &Value) -> Self {
        let mut ice_servers = Vec::new();
        if let Some(servers) = value.get("iceServers").and_then(Value::as_array) {
            for server in servers {
                match server.get("urls") {
                    Some(Value::String(url)) => ice_servers.push(url.clone()),
                    Some(Value::Array(urls)) => {
                        ice_servers.extend(urls.iter().filter_map(Value::as_str).map(String::from))
                    }
                    _ => {}
                }
            }
        }
        Self { ice_servers }
    }
}

/// State shared between the peer connection handler and the owning task.
struct Handler {
    state_tx: watch::Sender<String>,
    events: mpsc::UnboundedSender<Value>,
    connected_at: Arc<Mutex<Option<Instant>>>,
}

#[async_trait]
impl PeerConnectionEventHandler for Handler {
    async fn on_ice_candidate(
        &self,
        event: rtc::peer_connection::event::RTCPeerConnectionIceEvent,
    ) {
        if event.candidate.address.is_empty() {
            return;
        }
        if let Ok(candidate) = event.candidate.to_json() {
            // The tag tells the browser this candidate belongs to the native
            // screen connection instead of the audio/camera one.
            let mut data = json!(candidate);
            if let Some(fields) = data.as_object_mut() {
                fields.insert("stream".to_string(), json!(STREAM_ID));
            }
            let _ = self.events.send(json!({
                "type": "ice-candidate",
                "payload": {"data": data},
            }));
        }
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        let label = match state {
            RTCPeerConnectionState::Connected => "connected",
            RTCPeerConnectionState::Connecting => "connecting",
            RTCPeerConnectionState::Disconnected => "disconnected",
            RTCPeerConnectionState::Failed => "failed",
            RTCPeerConnectionState::Closed => "closed",
            _ => "new",
        };
        let _ = self.state_tx.send(label.to_string());
        if state == RTCPeerConnectionState::Connected {
            let mut connected = self.connected_at.lock().await;
            if connected.is_none() {
                *connected = Some(Instant::now());
            }
        }
    }
}

/// A native screen-sharing peer for one remote session.
pub struct ScreenPeer {
    pub session_id: String,
    pub connected_at: Arc<Mutex<Option<Instant>>>,
    pub state_rx: watch::Receiver<String>,
    pub events_rx: Mutex<mpsc::UnboundedReceiver<Value>>,
    pc: Arc<dyn PeerConnection>,
    track: Arc<TrackLocalStaticSample>,
    ssrc: u32,
    payload_type: PayloadType,
    closed: AtomicBool,
}

impl ScreenPeer {
    /// Builds the peer, adds the screen track and returns the SDP offer.
    pub async fn create(session_id: String, config: &PeerConfig) -> Result<(Self, Value)> {
        let mut media_engine = MediaEngine::default();
        let codec = RTCRtpCodecParameters {
            rtp_codec: RTCRtpCodec {
                mime_type: MIME_TYPE_H264.to_owned(),
                clock_rate: 90_000,
                channels: 0,
                sdp_fmtp_line: H264_FMTP.to_owned(),
                rtcp_feedback: vec![],
            },
            payload_type: H264_PAYLOAD_TYPE,
        };
        media_engine.register_codec(codec.clone(), RtpCodecKind::Video)?;
        let registry = register_default_interceptors(Registry::new(), &mut media_engine)?;
        let mut configuration = RTCConfigurationBuilder::new();
        if !config.ice_servers.is_empty() {
            configuration = configuration.with_ice_servers(
                config
                    .ice_servers
                    .iter()
                    .map(|url| rtc::peer_connection::configuration::RTCIceServer {
                        urls: vec![url.clone()],
                        ..Default::default()
                    })
                    .collect(),
            );
        }
        let configuration = configuration.build();
        let (state_tx, state_rx) = watch::channel("new".to_string());
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let connected_at = Arc::new(Mutex::new(None));
        let handler = Handler {
            state_tx,
            events: events_tx,
            connected_at: connected_at.clone(),
        };
        let built = PeerConnectionBuilder::new()
            .with_configuration(configuration)
            .with_media_engine(media_engine)
            .with_interceptor_registry(registry)
            .with_handler(Arc::new(handler))
            .with_runtime(
                webrtc::runtime::default_runtime()
                    .ok_or_else(|| anyhow!("runtime WebRTC indisponível"))?,
            )
            .with_udp_addrs(vec!["0.0.0.0:0".to_string()])
            .build()
            .await?;
        let pc: Arc<dyn PeerConnection> = Arc::new(built);
        let ssrc = {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(1);
            (nanos % u128::from(u32::MAX)) as u32 + 1
        };
        let track: Arc<TrackLocalStaticSample> = Arc::new(TrackLocalStaticSample::new(
            Instant::now(),
            MediaStreamTrack::new(
                STREAM_ID.to_owned(),
                TRACK_ID.to_owned(),
                "screen".to_owned(),
                RtpCodecKind::Video,
                vec![RTCRtpEncodingParameters {
                    rtp_coding_parameters: RTCRtpCodingParameters {
                        ssrc: Some(ssrc),
                        ..Default::default()
                    },
                    codec: codec.rtp_codec.clone(),
                    ..Default::default()
                }],
            ),
        )?);
        let sender: Arc<dyn RtpSender> = pc
            .add_track(Arc::clone(&track) as Arc<dyn TrackLocal>)
            .await?;
        let parameters = sender.get_parameters().await?;
        let payload_type = parameters
            .rtp_parameters
            .codecs
            .first()
            .map(|codec| codec.payload_type)
            .ok_or_else(|| anyhow!("o navegador não aceitou o codec H.264"))?;
        let offer = pc.create_offer(None).await?;
        pc.set_local_description(offer).await?;
        let local = pc
            .local_description()
            .await
            .ok_or_else(|| anyhow!("descrição local não disponível"))?;
        let peer = Self {
            session_id,
            connected_at,
            state_rx,
            events_rx: Mutex::new(events_rx),
            pc,
            track,
            ssrc,
            payload_type,
            closed: AtomicBool::new(false),
        };
        Ok((peer, json!({"sdp": local.sdp, "type": "offer"})))
    }
}

impl ScreenPeer {
    pub async fn accept_answer(&self, sdp: &str) -> Result<()> {
        let description = RTCSessionDescription::answer(sdp.to_owned())?;
        self.pc.set_remote_description(description).await?;
        Ok(())
    }

    pub async fn add_ice_candidate(&self, candidate: RTCIceCandidateInit) -> Result<()> {
        self.pc.add_ice_candidate(candidate).await?;
        Ok(())
    }

    /// Sends one encoded access unit. Returns false when the browser is not
    /// receiving yet, so the caller can wait instead of flooding the buffer.
    pub async fn send_access_unit(&self, unit: Vec<u8>, duration: Duration) -> bool {
        if self.closed.load(Ordering::Relaxed) {
            return false;
        }
        if *self.state_rx.borrow() != "connected" {
            return false;
        }
        let sample = Sample {
            data: unit.into(),
            duration,
            ..Sample::new(Instant::now())
        };
        match self
            .track
            .sample_writer(self.ssrc, self.payload_type)
            .write_sample(&sample)
            .await
        {
            Ok(()) => true,
            Err(error) => {
                tracing::debug!("falha ao enviar quadro de tela: {error}");
                false
            }
        }
    }

    pub fn is_connected(&self) -> bool {
        *self.state_rx.borrow() == "connected"
    }

    pub fn status(&self) -> String {
        self.state_rx.borrow().clone()
    }

    pub async fn close(&self) {
        if self.closed.swap(true, Ordering::Relaxed) {
            return;
        }
        let _ = self.pc.close().await;
    }
}

/// Number of frames sent per peer, used for statistics.
#[derive(Default)]
pub struct PeerStats {
    pub frames_sent: AtomicU32,
}

impl PeerStats {
    pub fn record(&self) {
        self.frames_sent.fetch_add(1, Ordering::Relaxed);
    }

    pub fn value(&self) -> u32 {
        self.frames_sent.load(Ordering::Relaxed)
    }
}
