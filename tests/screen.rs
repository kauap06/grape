//! Preferences written by earlier builds.
//!
//! Screen sharing runs in the browser now, but `config.json` from version 3.0.0
//! and older still carries a `screen` block. It must keep loading (and stay
//! neat) instead of failing the whole file.
#![cfg(windows)]

use grape::config::ScreenSettings;

#[test]
fn invalid_values_are_trimmed_instead_of_breaking_the_file() {
    let mut settings = ScreenSettings {
        source: "window:1".to_string(),
        cursor: true,
        method: "dxgi".to_string(),
        encoder_mode: "manual".to_string(),
        encoder: "nvenc".to_string(),
        codec: "av1".to_string(),
        quality: "ultra".to_string(),
        resolution: "8k".to_string(),
        fps: 24,
        bitrate_kbps: 500_000,
    };
    assert!(settings.sanitize(), "invalid values must be reported");
    assert_eq!(settings.method, "auto");
    assert_eq!(settings.encoder_mode, "manual");
    assert_eq!(settings.codec, "h264");
    assert_eq!(settings.quality, "balanced");
    assert_eq!(settings.resolution, "1080p");
    assert_eq!(settings.fps, 30);
    assert_eq!(settings.bitrate_kbps, 20_000);
    assert_eq!(settings.source, "window:1", "the source is never rewritten");
    assert!(!settings.sanitize(), "second pass is stable");
}

#[test]
fn default_settings_are_valid_and_need_no_repair() {
    let mut settings = ScreenSettings::default();
    assert!(!settings.sanitize());
    assert_eq!(settings.codec, "h264");
}

#[test]
fn an_empty_encoder_falls_back_to_auto() {
    let mut settings = ScreenSettings::default();
    settings.encoder = String::new();
    assert!(settings.sanitize());
    assert_eq!(settings.encoder, "auto");
}

#[test]
fn a_saved_share_source_is_never_rejected() {
    // A source saved by an older build only needs to survive the load.
    let mut settings = ScreenSettings::default();
    assert!(settings.source.is_empty(), "no source is preselected");
    settings.source = "window:4242".to_string();
    assert!(!settings.sanitize());
    assert_eq!(settings.source, "window:4242");
}
