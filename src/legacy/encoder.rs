//! Media Foundation H.264 encoding and real hardware capability detection.
//!
//! Every encoder listed in the UI is activated and asked to encode one frame
//! before it is marked available. A friendly name alone is not evidence that
//! the MFT can initialise.

use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::OnceLock;
use windows::core::{Interface, GUID, PWSTR};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::{VariantClear, VariantInit, VT_UI4};
use windows_capture::graphics_capture_api::GraphicsCaptureApi;

#[derive(Clone, Debug, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub dedicated_memory_mb: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct EncoderInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub hardware: bool,
    pub status: String,
    pub detail: String,
    pub recommended: bool,
}

impl EncoderInfo {
    pub fn available(&self) -> bool {
        self.status == "available"
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct HardwareInfo {
    pub gpus: Vec<GpuInfo>,
    pub encoders: Vec<EncoderInfo>,
    pub codecs: Vec<CodecInfo>,
    pub capture_methods: Vec<CaptureMethodInfo>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CodecInfo {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CaptureMethodInfo {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
}

static MF: OnceLock<std::result::Result<(), String>> = OnceLock::new();

fn mf_startup() -> Result<()> {
    let value = MF.get_or_init(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|error| format!("MFStartup falhou: {error}"))
    });
    match value {
        Ok(()) => Ok(()),
        Err(error) => Err(anyhow!(error.clone())),
    }
}

fn guid_id(guid: &GUID) -> String {
    format!(
        "{:08x}{:04x}{:04x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        guid.data1,
        guid.data2,
        guid.data3,
        guid.data4[0],
        guid.data4[1],
        guid.data4[2],
        guid.data4[3],
        guid.data4[4],
        guid.data4[5],
        guid.data4[6],
        guid.data4[7]
    )
}

fn pack_ratio(numerator: u32, denominator: u32) -> u64 {
    ((numerator as u64) << 32) | denominator as u64
}

fn pack_size(width: u32, height: u32) -> u64 {
    ((width as u64) << 32) | height as u64
}

fn friendly_name(activate: &IMFActivate) -> String {
    unsafe {
        let mut value = PWSTR::null();
        let mut length = 0u32;
        if activate
            .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut value, &mut length)
            .is_err()
        {
            return String::new();
        }
        let text = value.to_string().unwrap_or_default();
        CoTaskMemFree(Some(value.0 as *const c_void));
        text
    }
}

fn encoder_vendor(name: &str, hardware: bool) -> &'static str {
    let lower = name.to_lowercase();
    if lower.contains("intel") || lower.contains("quick sync") || lower.contains("qsv") {
        "intel_qsv"
    } else if lower.contains("nvidia") || lower.contains("nvenc") {
        "nvidia_nvenc"
    } else if lower.contains("amd") || lower.contains("amf") || lower.contains("advanced micro") {
        "amd_amf"
    } else if hardware {
        "hardware"
    } else {
        "software"
    }
}

fn is_h264(type_: &IMFMediaType) -> bool {
    unsafe {
        type_
            .GetGUID(&MF_MT_SUBTYPE)
            .map(|value| value == MFVideoFormat_H264)
            .unwrap_or(false)
    }
}

fn set_common(type_: &IMFMediaType, width: u32, height: u32, fps: u32, bitrate: u32) -> Result<()> {
    unsafe {
        type_.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        type_.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        type_.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
        type_.SetUINT64(&MF_MT_FRAME_SIZE, pack_size(width, height))?;
        type_.SetUINT64(&MF_MT_FRAME_RATE, pack_ratio(fps, 1))?;
        type_.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        type_.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_ratio(1, 1))?;
        let _ = type_.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32);
    }
    Ok(())
}

fn choose_output_type(
    transform: &IMFTransform,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
) -> Result<IMFMediaType> {
    let mut last_error = None;
    for index in 0..32 {
        let Ok(candidate) = (unsafe { transform.GetOutputAvailableType(0, index) }) else {
            break;
        };
        if !is_h264(&candidate) {
            continue;
        }
        if let Err(error) = set_common(&candidate, width, height, fps, bitrate) {
            last_error = Some(error.to_string());
            continue;
        }
        if unsafe { transform.SetOutputType(0, &candidate, 0) }.is_ok() {
            return Ok(candidate);
        }
        last_error = Some("o encoder recusou o tipo de saída H.264".to_string());
    }
    Err(anyhow!(
        "nenhum tipo de saída H.264 compatível ({})",
        last_error.unwrap_or_else(|| "encoder indisponível".to_string())
    ))
}

fn choose_input_type(transform: &IMFTransform, width: u32, height: u32, fps: u32) -> Result<()> {
    unsafe {
        let input = MFCreateMediaType().context("criar tipo de entrada")?;
        input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        input.SetUINT64(&MF_MT_FRAME_SIZE, pack_size(width, height))?;
        input.SetUINT64(&MF_MT_FRAME_RATE, pack_ratio(fps, 1))?;
        input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_ratio(1, 1))?;
        input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
        transform
            .SetInputType(0, &input, 0)
            .context("o encoder recusou entrada NV12")?;
    }
    Ok(())
}

fn configure_encoder(
    transform: &IMFTransform,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
) -> Result<()> {
    unsafe {
        if let Ok(attributes) = transform.GetAttributes() {
            let _ = attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
            let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
        }
        choose_output_type(transform, width, height, fps, bitrate)?;
        choose_input_type(transform, width, height, fps)?;
        let _ = transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
        let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
        let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
        // The negotiated rate control mode is the only one the encoder will
        // honour; overriding it is rejected with E_UNEXPECTED.
        let codec: Option<ICodecAPI> = transform.cast().ok();
        if let Some(codec) = codec {
            set_codec_u32(
                &codec,
                CODECAPI_AVEncMPVGOPSize,
                fps.saturating_mul(2).max(30),
            );
        }
    }
    Ok(())
}

unsafe fn set_codec_u32(codec: &ICodecAPI, api: GUID, value: u32) {
    let mut variant = VariantInit();
    (*variant.Anonymous.Anonymous).vt = VT_UI4;
    (*variant.Anonymous.Anonymous).Anonymous.ulVal = value;
    let _ = codec.SetValue(&api, &variant);
    let _ = VariantClear(&mut variant);
}

unsafe fn force_keyframe(transform: &IMFTransform) {
    let Ok(codec) = transform.cast::<ICodecAPI>() else {
        return;
    };
    set_codec_u32(&codec, CODECAPI_AVEncVideoForceKeyFrame, 1);
}

fn make_sample(data: &[u8], timestamp: i64, duration: i64) -> Result<IMFSample> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(data.len() as u32).context("criar buffer MF")?;
        let mut pointer: *mut u8 = std::ptr::null_mut();
        buffer.Lock(&mut pointer, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), pointer, data.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(data.len() as u32)?;
        let sample = MFCreateSample().context("criar amostra MF")?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(timestamp)?;
        sample.SetSampleDuration(duration)?;
        Ok(sample)
    }
}

fn output_buffer_info(transform: &IMFTransform) -> MFT_OUTPUT_STREAM_INFO {
    unsafe { transform.GetOutputStreamInfo(0).unwrap_or_default() }
}

/// Drives one Media Foundation H.264 encoder. The object is not Sync and lives
/// on the dedicated encoding thread.
/// Handle that owns the Media Foundation activation object. It is created,
/// driven and dropped on the same thread, which keeps it usable from an async
/// task without making the COM pointer cross threads by itself.
#[derive(Clone, Debug)]
pub struct EncoderHandle {
    activate: IMFActivate,
}

// SAFETY: the activation object is thread-agnostic in practice; the transform
// created from it only ever lives on the single share worker thread.
unsafe impl Send for EncoderHandle {}
unsafe impl Sync for EncoderHandle {}

// SAFETY: the transform is created, driven and dropped on that same worker
// thread, which is the only place it is ever touched.
unsafe impl Send for H264Encoder {}

/// True when the activation object is the inbox software encoder.
fn software_check() -> impl Fn(&IMFActivate) -> bool {
    |activate: &IMFActivate| {
        !hardware_attribute(activate)
            || cls_id(activate)
                .map(|guid| guid == CLSID_MSH264EncoderMFT)
                .unwrap_or(false)
    }
}

impl EncoderHandle {
    /// Resolves the activation object for a detected encoder.
    pub fn new(info: &EncoderInfo) -> Result<Self> {
        mf_startup()?;
        let is_software = software_check();
        let available = enumerate_activates();
        if available.is_empty() {
            return Err(anyhow!("Nenhum encoder H.264 disponível"));
        }
        // The detected id is what the user saw and chose, so it is resolved
        // back to the same transform instead of guessing by position.
        let wanted = info.id.strip_prefix("mft:").map(str::to_string);
        let matched = wanted.as_deref().and_then(|wanted| {
            available.iter().find(|activate| {
                cls_id(activate)
                    .map(|guid| guid_id(&guid) == wanted)
                    .unwrap_or(false)
            })
        });
        let activate = match matched {
            Some(activate) => activate.clone(),
            None if info.hardware => available
                .iter()
                .find(|activate| !is_software(activate))
                .cloned()
                .ok_or_else(|| anyhow!("Nenhum encoder de hardware disponível"))?,
            None => available
                .iter()
                .find(|activate| is_software(activate))
                .cloned()
                .or_else(|| available.first().cloned())
                .ok_or_else(|| anyhow!("Nenhum encoder H.264 disponível"))?,
        };
        Ok(Self { activate })
    }

    /// Encoder prepared on the calling thread and then handed to the share
    /// task, which captures and encodes on a worker thread.
    pub fn prepare(self, width: u32, height: u32, fps: u32, bitrate: u32) -> Result<H264Encoder> {
        H264Encoder::new(&self.activate, width, height, fps, bitrate)
    }
}

pub struct H264Encoder {
    transform: IMFTransform,
    width: u32,
    height: u32,
    #[allow(dead_code)]
    fps: u32,
    force_key: bool,
    timestamp: i64,
    duration: i64,
    output_size: u32,
    provides_samples: bool,
    /// Async MFTs (Intel QSV, NVENC) need the event loop driven explicitly.
    async_mode: bool,
    events: Vec<IMFMediaEventGenerator>,
}

/// Polls the encoder's event queues until all the given MFTs report that new
/// data is available. Returns false when the encoder never signalled output.
unsafe fn wait_for_events(generators: &[IMFMediaEventGenerator]) -> bool {
    // An async encoder signals each step through its event queue; the frame
    // can only be collected once METransformHaveOutput has been raised.
    for _ in 0..250 {
        for generator in generators {
            // Bounded on purpose: draining an event can make the encoder raise
            // the next one immediately, which must not spin forever.
            for _ in 0..16 {
                let Ok(event) = generator.GetEvent(MF_EVENT_FLAG_NO_WAIT) else {
                    break;
                };
                if event.GetType() == Ok(METransformHaveOutput.0 as u32) {
                    return true;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    false
}

impl H264Encoder {
    /// Releases the transform at the end of a share.
    pub fn close(&mut self) {
        unsafe {
            let _ = self.transform.ProcessMessage(
                windows::Win32::Media::MediaFoundation::MFT_MESSAGE_COMMAND_FLUSH,
                0,
            );
        }
    }

    pub fn new(
        activate: &IMFActivate,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
    ) -> Result<Self> {
        mf_startup()?;
        unsafe {
            let transform: IMFTransform = activate
                .ActivateObject()
                .context("ativar o encoder de vídeo")?;
            if let Ok(attributes) = transform.GetAttributes() {
                let _ = attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
                let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            }
            configure_encoder(&transform, width, height, fps, bitrate)?;
            // Async encoders only produce output inside a streaming session.
            let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
            let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
            let info = output_buffer_info(&transform);
            let declared_async = transform
                .GetAttributes()
                .ok()
                .and_then(|attributes| attributes.GetUINT32(&MF_TRANSFORM_ASYNC).ok())
                .map(|value| value != 0)
                .unwrap_or(false);
            // The call protocol follows the MFT: an async encoder is driven by
            // its event queue, every other one synchronously.
            let async_mode = declared_async;
            if declared_async {
                tracing::debug!("encoder assíncrono detectado (MF_TRANSFORM_ASYNC)");
            }
            let mut events = Vec::new();
            if async_mode {
                if transform.cast::<IMFMediaEventGenerator>().is_ok() {
                    events.push(transform.cast()?);
                }
                if let Ok(collector) = transform.GetOutputStreamInfo(0) {
                    if collector.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32) != 0 {
                        tracing::debug!("encoder assíncrono fornece as próprias amostras");
                    }
                }
            }
            Ok(Self {
                transform,
                width,
                height,
                fps,
                force_key: true,
                timestamp: 0,
                duration: 10_000_000 / i64::from(fps.max(1)),
                output_size: info.cbSize.max(width * height * 2),
                provides_samples: info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0,
                async_mode,
                events,
            })
        }
    }

    pub fn request_keyframe(&mut self) {
        self.force_key = true;
    }

    /// Encodes one tightly packed NV12 frame and returns complete Annex-B access units.
    pub fn encode(&mut self, nv12: &[u8]) -> Result<Vec<Vec<u8>>> {
        if nv12.len() < self.width as usize * self.height as usize * 3 / 2 {
            return Err(anyhow!("quadro NV12 menor que o esperado"));
        }
        unsafe {
            if self.force_key {
                force_keyframe(&self.transform);
                self.force_key = false;
            }
            let duration = self.duration;
            let sample = make_sample(nv12, self.timestamp, duration)?;
            self.timestamp = self.timestamp.saturating_add(duration);
            // Hardware encoders such as Intel QSV refuse new input until the
            // frames already queued are drained, so MF_E_NOTACCEPTING just
            // means "collect output first", not a broken encoder.
            let mut frames = Vec::new();
            let mut last_error: Option<windows::core::Error> = None;
            let mut accepted = false;
            for _ in 0..8 {
                match self.transform.ProcessInput(0, &sample, 0) {
                    Ok(()) => {
                        accepted = true;
                        break;
                    }
                    Err(error) if error.code() == MF_E_NOTACCEPTING => {
                        last_error = Some(error);
                        frames.extend(self.drain_output()?);
                    }
                    Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        self.renegotiate_output()?;
                    }
                    Err(error) => return Err(anyhow!("o encoder recusou o quadro: {error}")),
                }
            }
            if !accepted {
                return Err(anyhow!(
                    "o encoder recusou o quadro: {}",
                    last_error
                        .map(|error| error.to_string())
                        .unwrap_or_else(|| "entrada recusada".to_string())
                ));
            }
            frames.extend(self.drain_output()?);
            Ok(frames)
        }
    }

    fn drain_output(&mut self) -> Result<Vec<Vec<u8>>> {
        let mut frames = Vec::new();
        for _ in 0..8 {
            let mut output = MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: ManuallyDrop::new(None),
                dwStatus: 0,
                pEvents: ManuallyDrop::new(None),
            };
            if !self.provides_samples {
                unsafe {
                    let buffer = MFCreateMemoryBuffer(self.output_size)?;
                    let sample = MFCreateSample()?;
                    sample.AddBuffer(&buffer)?;
                    output.pSample = ManuallyDrop::new(Some(sample));
                }
            }
            // An encoder that never signals cannot be driven asynchronously,
            // so it is driven synchronously from then on. The decision is fixed
            // for the whole frame so the input flags stay consistent.
            if self.async_mode
                && (self.events.is_empty() || !unsafe { wait_for_events(&self.events) })
            {
                self.async_mode = false;
            }
            let flags = 0u32;
            let mut status = 0u32;
            let result = unsafe {
                self.transform
                    .ProcessOutput(flags, std::slice::from_mut(&mut output), &mut status)
            };
            let _ = status;
            match result {
                Ok(()) => {
                    let sample = unsafe { ManuallyDrop::take(&mut output.pSample) };
                    if let Some(sample) = sample {
                        unsafe {
                            if let Ok(buffer) = sample.ConvertToContiguousBuffer() {
                                let mut pointer: *mut u8 = std::ptr::null_mut();
                                let mut length = 0u32;
                                if buffer.Lock(&mut pointer, None, Some(&mut length)).is_ok() {
                                    frames.push(
                                        std::slice::from_raw_parts(pointer, length as usize)
                                            .to_vec(),
                                    );
                                    let _ = buffer.Unlock();
                                }
                            }
                        }
                    }
                    let _ = unsafe { ManuallyDrop::take(&mut output.pEvents) };
                }
                Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.renegotiate_output()?;
                    continue;
                }
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => break,
                Err(error) => return Err(anyhow!("ProcessOutput falhou: {error}")),
            }
        }
        Ok(frames)
    }

    fn renegotiate_output(&mut self) -> Result<()> {
        unsafe {
            let mut chosen = None;
            for index in 0..32 {
                let Ok(type_) = self.transform.GetOutputAvailableType(0, index) else {
                    break;
                };
                if is_h264(&type_) && self.transform.SetOutputType(0, &type_, 0).is_ok() {
                    chosen = Some(type_);
                    break;
                }
            }
            if chosen.is_none() {
                return Err(anyhow!("o encoder não expôs saída H.264 após renegociar"));
            }
            let info = output_buffer_info(&self.transform);
            self.output_size = info.cbSize.max(self.width * self.height * 2);
            self.provides_samples = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
        }
        Ok(())
    }
}

pub fn probe(activate: &IMFActivate) -> std::result::Result<(), String> {
    const PROBE_WIDTH: u32 = 320;
    const PROBE_HEIGHT: u32 = 180;
    mf_startup().map_err(|error| error.to_string())?;
    let mut encoder = H264Encoder::new(activate, PROBE_WIDTH, PROBE_HEIGHT, 30, 600_000)
        .map_err(|error| error.to_string())?;
    let frame = vec![16u8; PROBE_WIDTH as usize * PROBE_HEIGHT as usize * 3 / 2];
    // Several frames, because the first calls of an encoder can fail before
    // it settles; the probe only passes when real data comes out.
    let mut total = 0usize;
    let mut last_error = String::new();
    for _ in 0..3 {
        match encoder.encode(&frame) {
            Ok(units) => total += units.iter().map(|unit| unit.len()).sum::<usize>(),
            Err(error) => last_error = error.to_string(),
        }
    }
    // Activation objects hand out a single transform instance; releasing it
    // here keeps the next real activation usable.
    let _ = unsafe { activate.ShutdownObject() };
    let _ = &last_error;
    if total == 0 {
        Err(if last_error.is_empty() {
            "o encoder aceitou o quadro, mas não produziu vídeo".to_string()
        } else {
            last_error
        })
    } else {
        Ok(())
    }
}

fn enumerate_activates() -> Vec<IMFActivate> {
    unsafe {
        let input = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_NV12,
        };
        let output = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_H264,
        };
        let mut pointer: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        let flags = MFT_ENUM_FLAG_ALL | MFT_ENUM_FLAG_SORTANDFILTER;
        if MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags,
            Some(&input),
            Some(&output),
            &mut pointer,
            &mut count,
        )
        .is_err()
            || pointer.is_null()
        {
            return Vec::new();
        }
        let values = std::slice::from_raw_parts(pointer, count as usize)
            .iter()
            .filter_map(|value| value.clone())
            .collect();
        CoTaskMemFree(Some(pointer as *const c_void));
        values
    }
}

fn hardware_attribute(activate: &IMFActivate) -> bool {
    unsafe {
        let mut value = PWSTR::null();
        let mut length = 0u32;
        activate
            .GetAllocatedString(&MFT_ENUM_HARDWARE_URL_Attribute, &mut value, &mut length)
            .is_ok()
    }
}

fn cls_id(activate: &IMFActivate) -> Option<GUID> {
    unsafe { activate.GetGUID(&MFT_TRANSFORM_CLSID_Attribute).ok() }
}

/// Enumerates GPUs visible through DXGI for the hardware panel.
pub fn gpus() -> Vec<GpuInfo> {
    let mut result = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return result;
        };
        for index in 0..8 {
            let Ok(adapter) = factory.EnumAdapters1(index) else {
                break;
            };
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let name = String::from_utf16_lossy(
                &desc
                    .Description
                    .iter()
                    .take_while(|value| **value != 0)
                    .copied()
                    .collect::<Vec<u16>>(),
            );
            if name.trim().is_empty() {
                continue;
            }
            let vendor = match desc.VendorId {
                0x8086 => "Intel",
                0x10DE => "NVIDIA",
                0x1002 => "AMD",
                _ => "Outro",
            };
            result.push(GpuInfo {
                name,
                vendor: vendor.to_string(),
                dedicated_memory_mb: desc.DedicatedVideoMemory as u64 / 1024 / 1024,
            });
        }
    }
    result
}

/// Detects hardware and software H.264 encoders, probing each one with a real frame.
impl HardwareInfo {
    /// Placeholder used when detection itself could not complete. Nothing is
    /// claimed to work, so the UI never offers a backend that was not probed.
    pub fn detect_failed() -> Self {
        let mut codecs = codec_list();
        codecs
            .iter_mut()
            .filter(|codec| codec.status == "available")
            .for_each(|codec| {
                codec.status = "unavailable".to_string();
                codec.detail = "A detecção não pôde ser concluída".to_string();
            });
        let capture_methods = capture_methods()
            .into_iter()
            .map(|method| CaptureMethodInfo {
                status: "unavailable".to_string(),
                detail: "A detecção não pôde ser concluída".to_string(),
                ..method
            })
            .collect();
        Self {
            gpus: Vec::new(),
            encoders: Vec::new(),
            codecs,
            capture_methods,
        }
    }
}

pub fn detect() -> HardwareInfo {
    let mut seen = std::collections::HashSet::new();
    let mut encoders = Vec::new();
    for activate in enumerate_activates() {
        let name = friendly_name(&activate);
        let Some(guid) = cls_id(&activate) else {
            continue;
        };
        let id = format!("mft:{}", guid_id(&guid));
        if !seen.insert(id.clone()) {
            continue;
        }
        let hardware = hardware_attribute(&activate);
        // The probe error is what the user needs to know why a GPU encoder is
        // listed but unusable, so it is kept instead of a generic message.
        let (status, detail) = match probe(&activate) {
            Ok(()) => (
                "available".to_string(),
                "Inicializou e codificou um quadro de teste".to_string(),
            ),
            Err(error) => {
                tracing::info!("encoder {name} indisponível: {error}");
                let detail =
                    format!("A sonda de teste falhou ({error}); pode ser escolhido manualmente");
                ("init_failed".to_string(), detail)
            }
        };
        let kind = encoder_vendor(&name, hardware).to_string();
        encoders.push(EncoderInfo {
            id,
            name: if name.trim().is_empty() {
                "Codificador H.264".to_string()
            } else {
                name
            },
            kind,
            hardware,
            status,
            detail,
            recommended: false,
        });
    }

    if !encoders.iter().any(|item| item.kind == "software") {
        // The inbox software encoder is not activatable by its class alone, so
        // the first enumerated transform of that class is described instead.
        let inbox = |activate: &IMFActivate| {
            cls_id(activate)
                .map(|guid| guid == CLSID_MSH264EncoderMFT)
                .unwrap_or(false)
        };
        if let Some(activate) = enumerate_activates()
            .into_iter()
            .find(|activate| inbox(activate))
        {
            let name = friendly_name(&activate);
            let probe_status = match probe(&activate) {
                Ok(()) => "available".to_string(),
                Err(error) => {
                    tracing::warn!("encoder de software indisponível: {error}");
                    "init_failed".to_string()
                }
            };
            let guid = cls_id(&activate).unwrap_or_else(GUID::zeroed);
            let probe_detail = match probe_status.as_str() {
                "available" => "Fallback por CPU disponível".to_string(),
                _ => "O encoder de software do Windows não inicializou".to_string(),
            };
            encoders.push(EncoderInfo {
                id: format!("mft:{}", guid_id(&guid)),
                name: if name.trim().is_empty() {
                    "Codificador H.264 do Windows".to_string()
                } else {
                    name
                },
                kind: "software".to_string(),
                hardware: false,
                status: probe_status.clone(),
                detail: probe_detail,
                recommended: false,
            });
        }
    }

    let rank = |kind: &str| match kind {
        "intel_qsv" => 0,
        "nvidia_nvenc" => 1,
        "amd_amf" => 2,
        "hardware" => 3,
        "software" => 4,
        _ => 5,
    };
    encoders.sort_by_key(|item| (rank(&item.kind), item.status != "available"));
    // The recommendation is what automatic mode uses without asking anyone.
    // Only an encoder confirmed by a complete probe may take that role: an
    // encoder that failed the probe can still be picked by hand, but it is
    // never chosen silently.
    if let Some(first) = encoders.iter_mut().find(|item| item.available()) {
        first.recommended = true;
    }

    HardwareInfo {
        gpus: gpus(),
        encoders,
        codecs: codec_list(),
        capture_methods: capture_methods(),
    }
}

/// Codecs this build can actually produce. Only H.264 is implemented and
/// verified; VP9/AV1 stay unavailable instead of being offered and failing.
fn codec_list() -> Vec<CodecInfo> {
    vec![
        CodecInfo {
            id: "h264".to_string(),
            label: "H.264".to_string(),
            status: "available".to_string(),
            detail: "Codificação nativa por Media Foundation; compatível com todos os convidados"
                .to_string(),
        },
        CodecInfo {
            id: "vp9".to_string(),
            label: "VP9".to_string(),
            status: "unavailable".to_string(),
            detail: "Não há encoder VP9 nativo implementado nesta versão".to_string(),
        },
        CodecInfo {
            id: "av1".to_string(),
            label: "AV1".to_string(),
            status: "unavailable".to_string(),
            detail: "AV1 não verificado; não é oferecido para evitar falhas em tempo de execução"
                .to_string(),
        },
    ]
}

/// Capture backends available on this Windows version.
fn capture_methods() -> Vec<CaptureMethodInfo> {
    // The capture API itself is queried, so an old Windows build reports this
    // as unsupported instead of failing when sharing starts.
    let (status, detail) = match GraphicsCaptureApi::is_supported() {
        Ok(true) => (
            "available",
            "Captura nativa de monitor e janela, com cursor opcional".to_string(),
        ),
        Ok(false) => (
            "unsupported",
            "O Windows desta máquina não tem Windows Graphics Capture (Windows 10 1903+)"
                .to_string(),
        ),
        Err(error) => ("init_failed", format!("A API de captura falhou: {error}")),
    };
    vec![CaptureMethodInfo {
        id: "wgc".to_string(),
        label: "Windows Graphics Capture".to_string(),
        status: status.to_string(),
        detail,
    }]
}

/// Picks the requested encoder, or the best available one in automatic mode.
pub fn choose_encoder<'a>(
    info: &'a HardwareInfo,
    encoder_mode: &str,
    encoder_id: &str,
) -> Result<&'a EncoderInfo> {
    if encoder_mode == "manual" && encoder_id != "auto" {
        let selected = info
            .encoders
            .iter()
            .find(|item| item.id == encoder_id)
            .ok_or_else(|| anyhow!("O encoder escolhido não está disponível neste PC"))?;
        if !selected.available() {
            return Err(anyhow!(
                "O encoder escolhido não inicializou. Escolha outro ou use o modo automático."
            ));
        }
        return Ok(selected);
    }
    info.encoders
        .iter()
        .find(|item| item.available())
        .ok_or_else(|| {
            anyhow!(
                "Nenhum encoder H.264 disponível. Verifique os drivers de vídeo ou use o codificador de software do Windows."
            )
        })
}
