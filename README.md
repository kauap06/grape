# Grape

> Local-first voice, video and screen sharing rooms. Self-hosted, no accounts, no central server.

![Grape](frontend/assets/img/logo-grape.png)

## Features

- **Zero-config rooms** — Create or join a room with a simple code (e.g., `G2K4J7...`)
- **Voice & video** — Low-latency WebRTC mesh; camera on/off per participant
- **Screen sharing with audio** — Share a tab, window or entire screen; system audio included
- **Switch sources live** — Change the shared screen/window without stopping the stream
- **Multi-stream view** — Watch up to 4 screens simultaneously in a grid (Multistream)
- **Chat** — In-room text messages with history
- **Host controls** — Mute all, kick, transfer host, lock room
- **Cross-platform desktop app** — Built with Rust + Tauri 2 (Windows first, Linux/macOS planned)

## Quick Start

### Prerequisites

- **Rust** 1.77+ (stable)
- **Windows 10/11** (primary target; Linux/macOS experimental)
- **Visual Studio 2022 Build Tools** with **C++ Desktop Development** workload (for `windows-rs` crate)

### Build

```bash
# Clone
git clone https://github.com/your-org/grape.git
cd grape

# Install Rust if needed
# https://rustup.rs/

# Build release (includes frontend assets bundled via Tauri)
cargo build --release

# Run
./target/release/grape.exe
```

### Portable Distribution

```bash
# After cargo build --release
mkdir grape-portable
cp target/release/grape.exe grape-portable/
cp -r frontend grape-portable/
# Optionally zip it
```

### Windows Installer (Inno Setup 7)

```bash
# Requires Inno Setup 7 installed
ISCC.exe installer_grape.iss
# Output: dist/grape-setup-3.0.0.exe
```

## Architecture

```
grape/
├── src/                    # Rust backend (Tauri 2 + Axum + WebRTC)
│   ├── lib.rs              # Library entry, Tauri commands
│   ├── main.rs             # Binary entry, window setup
│   ├── signaling.rs        # WebSocket signaling server
│   ├── rooms.rs            # Room state, participant management
│   ├── networking.rs       # ICE, STUN, TURN helpers
│   ├── http.rs             # Axum HTTP API (join, preferences)
│   ├── config.rs           # Config loading, defaults
│   └── ...                 # preferences, discovery, security, etc.
├── frontend/               # Vanilla JS + HTML + CSS (no bundler)
│   ├── index.html          # Landing / room code entry
│   ├── room.html           # Call UI (stage, sidebar, dock)
│   └── assets/
│       ├── js/             # room.js (core), utils.js, webrtc/, media/
│       ├── css/            # room.css, theme.css, main.css
│       └── img/, sound/, fonts/
├── installer_grape.iss     # Inno Setup script (dark Grape theme)
├── installer-assets/       # Sidebar bitmap, logo, validation script
├── Cargo.toml
└── build.rs                # Tauri build script (icons, permissions)
```

## Key Implementation Details

### WebRTC Mesh

- Full mesh (each participant connects to every other)
- 4 fixed transceiver roles: `audio`, `camera`, `screen`, `screenAudio`
- Tracks swapped via `replaceTrack()` — renegotiation only when direction changes
- Screen audio captured via `getDisplayMedia({ audio: true })` and sent on `screenAudio` channel

### Screen Sharing

- Default captures system audio (`audio: true`)
- **Switch screen live**: `switchScreenShare()` opens picker again, swaps video+audio tracks on all peer connections without stopping the stream
- Host-only (enforced by client + server)

### Installer (Inno Setup 7)

- Dark theme: charcoal `#0D0C12`, purple `#792FE8` / `#963FFF`
- Custom sidebar with logo, tagline, vertical progress (Welcome → Install → Finish)
- Purple primary button overlay (clicks forwarded to native Next/Install)
- Installs to `%LOCALAPPDATA%\Grape` (no admin required)
- Silent install/upgrade/uninstall supported (`/VERYSILENT /NORESTART`)

## Configuration

Environment variables / `tauri.conf.json`:

```json
{
  "build": { "devPath": "http://localhost:5173", "distDir": "../frontend" },
  "app": { "windows": [{ "title": "Grape", "width": 1280, "height": 720 }] }
}
```

## Scripts

```bash
# Development (frontend served by Vite, backend by cargo)
cargo tauri dev

# Production build
cargo tauri build

# Validate installer (requires built .exe)
pwsh installer-assets/validate-setup.ps1
```

## License

MIT — see [LICENSE](LICENSE).

---

*Built with [Rust](https://www.rust-lang.org/), [Tauri 2](https://tauri.app/), [Axum](https://github.com/tokio-rs/axum), [webrtc-rs](https://github.com/webrtc-rs/webrtc).*