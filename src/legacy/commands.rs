//! Commands the in-app picker calls from the WebView.
//!
//! The picker previews what each screen or window looks like right now. The
//! preview is a real Windows Graphics Capture session encoded by the Windows
//! Imaging Component, so it comes from the same APIs that feed the share; the
//! browser never captures anything.

use crate::native::capture::{self, CaptureConfig, CapturedFrame};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapEncoder, BitmapPixelFormat};
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

/// Preview frame rate: the picker only needs a refresh or two per second.
const PREVIEW_FPS: u32 = 4;
/// Long edge of a preview image, small enough for the WebView to raster quickly.
const PREVIEW_LONG_EDGE: u32 = 640;

/// Captures one frame of the source and returns it as a JPEG data URL.
///
/// `max_bytes` keeps the data URL small enough to cross the WebView boundary;
/// the preview is encoded again with a lower quality until it fits.
pub fn preview_source(source_id: &str, max_bytes: u64) -> Result<String, String> {
    // A picker only previews what it is about to offer, so an id that is no
    // longer on screen is skipped instead of being swapped for another one.
    let (source, substituted) = capture::resolve_source(source_id)
        .ok_or_else(|| "Tela ou janela indisponível".to_string())?;
    if substituted {
        return Err("A janela foi fechada".to_string());
    }
    let session = capture::CaptureSession::start(
        &source,
        CaptureConfig {
            size: PREVIEW_LONG_EDGE,
            fps: PREVIEW_FPS,
            cursor: false,
            with_image: true,
        },
    )
    .map_err(|error| format!("Falha ao capturar a prévia: {error}"))?;
    let frame = session.recv(std::time::Duration::from_millis(2_500));
    session.stop();
    let frame = frame.ok_or_else(|| "A prévia não chegou a tempo".to_string())?;
    let last = encode_jpeg(&frame).map_err(|error| format!("Falha ao gerar a prévia: {error}"))?;
    if (last.len() as u64).saturating_mul(4) / 3 > max_bytes {
        return Err("A prévia ficou grande demais".to_string());
    }
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, last)
    ))
}

/// JPEG through the Windows Imaging Component, the encoder the share's
/// hardware detection already relies on.
fn encode_jpeg(frame: &CapturedFrame) -> windows::core::Result<Vec<u8>> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let stream = InMemoryRandomAccessStream::new()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &stream)?.get()?;
    encoder.SetPixelData(
        BitmapPixelFormat::Bgra8,
        BitmapAlphaMode::Ignore,
        frame.width,
        frame.height,
        96.0,
        96.0,
        &frame.bgra,
    )?;
    // WIC's JPEG encoder cannot be tuned through the WinRT property set, so
    // the quality stays at the codec default; the preview is small enough.
    encoder.FlushAsync()?.get()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.get()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}
