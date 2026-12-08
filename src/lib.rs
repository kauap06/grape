//! Grape: local-first rooms hosted by the room creator's own PC.
//!
//! The binary embeds the original frontend and serves it from an in-process
//! HTTPS/WebSocket server.  All state is local to the host; guests connect over
//! the host's Radmin VPN (or LAN) address.

pub mod app;
pub mod config;
pub mod discovery;
pub mod http;
pub mod networking;
pub mod preferences;
pub mod rooms;
pub mod security;
pub mod server;
pub mod sessions;
pub mod signaling;
pub mod util;

pub use app::run;

/// Title of the application window.
pub const WINDOW_TITLE: &str = "Grape";
