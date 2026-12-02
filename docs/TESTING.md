# Gaming Calls - Testing Guide

## Overview

This document describes the testing procedures for the Gaming Calls platform.

## Prerequisites

- Two or more browsers (Chrome, Firefox, Edge, Safari)
- Webcam and microphone
- HTTPS or localhost (required for media APIs)
- Two separate browser profiles or incognito windows

## Test Environment Setup

### Local Development

```bash
# Start servers
bin/start-host.bat     # Windows (starts both HTTP on 8181 and WebSocket on 8182)
./bin/start-dev.sh     # Linux/macOS

# Or manually:
# Terminal 1: php server/websocket-server.php
# Terminal 2: php -S 0.0.0.0:8181 -t public
```

## Test Cases

### 1. Home Page & Profile

| Step | Action | Expected Result |
|------|--------|-----------------|
| 1.1 | Open http://localhost:8181 | Home page loads with dark theme |
| 1.2 | Enter display name | Name saved to localStorage |
| 1.3 | Select avatar | Avatar preview updates |
| 1.4 | Upload custom avatar | Custom image shown in preview |
| 1.5 | Toggle preferences | Settings saved to localStorage |
| 1.6 | Click "Configurações" in the sidebar | Settings page opens inside the main window with device selectors |
| 1.7 | Select camera/mic/speaker | Devices populate correctly |
| 1.8 | Click "Test Devices" | Media permission requested, test passes |

### 2. Room Creation

| Step | Action | Expected Result |
|------|--------|-----------------|
| 2.1 | Enter room name "Test Room" | Name accepted |
| 2.2 | Set max participants to 8 | Value accepted |
| 2.3 | Click "Criar Sala" | Redirects to room.php with invite code |
| 2.4 | Verify URL contains ?code=XXXX | Invite code in URL |
| 2.5 | Copy invite link | Link copied to clipboard |
| 2.6 | Verify room name in header | Room name displayed |

### 3. Joining Room

| Step | Action | Expected Result |
|------|--------|-----------------|
| 3.1 | Open new incognito window | Fresh session |
| 3.2 | Paste invite link | Loads join page |
| 3.3 | Enter different display name | Name accepted |
| 3.4 | Click "Entrar na Sala" | Joins room successfully |
| 3.5 | Both windows show 2 participants | Participant count = 2 |

### 4. Participant Tabs

| Step | Action | Expected Result |
|------|--------|-----------------|
| 4.1 | Verify tabs bar shows both users | Two tabs visible |
| 4.2 | Click second user's tab | Main view switches to their stream |
| 4.3 | Click first user's tab | Switches back to first stream |
| 4.4 | Verify tab shows mic/cam/screen icons | Status indicators accurate |
| 4.5 | Verify tab shows connection status | Green dot for connected |

### 5. Audio/Video Communication

| Step | Action | Expected Result |
|------|--------|-----------------|
| 5.1 | Enable microphone in both | Audio flows both ways |
| 5.2 | Enable camera in both | Video visible in tabs |
| 5.3 | Mute microphone | Mic icon shows muted, audio stops |
| 5.4 | Unmute microphone | Audio resumes |
| 5.5 | Turn off camera | Video stops, avatar shown |
| 5.6 | Turn on camera | Video resumes |

### 6. Screen Sharing

| Step | Action | Expected Result |
|------|--------|-----------------|
| 6.1 | Click "Tela" button | Browser screen picker opens |
| 6.2 | Select "Entire Screen" | Screen share starts |
| 6.3 | Verify screen tab indicator | Screen icon shows active |
| 6.4 | Switch to other tab | Can view shared screen |
| 6.5 | Click "Stop Sharing" in browser | Screen share ends, returns to camera |
| 6.6 | Select "Window" share | Shares specific application |

### 7. Stream Composition (Streamer Controls)

| Step | Action | Expected Result |
|------|--------|-----------------|
| 7.1 | As streamer, click "Foco na Tela" | Screen large, camera small |
| 7.2 | Click "Foco na Câmera" | Camera large, screen small |
| 7.3 | Click "Lado a Lado" | Both side by side |
| 7.4 | Click "Tela Cheia" | Screen fills view |
| 7.5 | Click "Layout Personalizado" | Draggable camera window |
| 7.6 | Drag camera window | Position updates |
| 7.7 | Resize camera window | Size updates |
| 7.8 | Click "Restaurar Padrão" | Returns to screen focus |

### 8. Participant Sidebar

| Step | Action | Expected Result |
|------|--------|-----------------|
| 8.1 | Click participants icon | Sidebar opens |
| 8.2 | Verify participant list | Both users listed |
| 8.3 | Click user in sidebar | Switches main view |
| 8.4 | Close sidebar | Sidebar closes |

### 9. Chat

| Step | Action | Expected Result |
|------|--------|-----------------|
| 9.1 | Click chat icon | Chat sidebar opens |
| 9.2 | User A sends a message | Message appears in User A and User B windows |
| 9.3 | User B sends a message | Message appears in User A and User B windows |
| 9.4 | Verify sender name and timestamp | Each message shows who sent it and when |
| 9.5 | Verify own messages aligned right | Visual distinction for own messages |
| 9.6 | Close chat | Sidebar closes |
| 9.7 | User A sends message while User B's chat is closed | User B sees a `!` badge on the chat tab |
| 9.8 | User B opens chat | `!` badge is removed |
| 9.9 | User A sends a message | User A does not see a `!` badge for their own message |
| 9.10 | Send an empty message | Rejected (no message added) |
| 9.11 | Send a message longer than 500 chars | Rejected with error |

### 10. Participant Limit

| Step | Action | Expected Result |
|------|--------|-----------------|
| 10.1 | Create room with max participants 10 | Room accepts up to 10 participants |
| 10.2 | Have 10 participants join | All 10 join successfully |
| 10.3 | Have an 11th participant join | Rejected: room is full |
| 10.4 | Have two participants join simultaneously | Room count stays at or below 10 |
| 10.5 | One participant leaves; an 11th joins | The new participant joins (slot freed) |

### 11. Active Speaker Indicator

| Step | Action | Expected Result |
|------|--------|-----------------|
| 11.1 | Participant speaks into microphone | Green border appears around their avatar/card |
| 11.2 | Participant stops speaking | Green border disappears |
| 11.3 | Multiple participants speak | Each speaking participant shows the green border independently |

### 12. User Avatars

| Step | Action | Expected Result |
|------|--------|-----------------|
| 12.1 | Participant with custom avatar joins | Avatar image shown beside their name |
| 12.2 | Participant with gradient avatar joins | Gradient color + initial shown beside their name |
| 12.3 | Participant with no avatar joins | Initials fallback shown beside their name |

### 10. Connection Handling

| Step | Action | Expected Result |
|------|--------|-----------------|
| 10.1 | Refresh one browser | Reconnects, participant list updates |
| 10.2 | Close one tab | Other user sees "left" notification |
| 10.3 | Rejoin with same invite | Works correctly |
| 10.4 | Stop WebSocket server | Shows disconnected status |
| 10.5 | Restart WebSocket server | Auto-reconnects |

### 11. Network Conditions (Chrome DevTools)

| Condition | Test |
|-----------|------|
| Offline | Verify reconnection |
| Slow 3G | Video quality adapts |
| Fast 3G | Functional but lower quality |
| Online | Full quality |

### 12. Device Permissions

| Scenario | Test |
|----------|------|
| Camera denied | Graceful error, retry button |
| Microphone denied | Graceful error, retry button |
| Screen share denied | Graceful error |
| No camera available | Shows "No camera" message |

### 13. Responsive Design

| Resolution | Test |
|------------|------|
| 1920x1080 | Full layout works |
| 1366x768 | All elements accessible |
| 768x1024 (tablet) | Sidebars overlay correctly |
| 375x667 (mobile) | Toolbar buttons icon-only |

### 14. Browser Compatibility

| Browser | Version | Status |
|---------|---------|--------|
| Chrome | 120+ | ✓ Full support |
| Firefox | 115+ | ✓ Full support |
| Edge | 120+ | ✓ Full support |
| Safari | 17+ | ✓ Full support |

## Performance Benchmarks

### Target Metrics

| Metric | Target |
|--------|--------|
| Initial load | < 2s |
| Room join | < 1s |
| First video frame | < 3s |
| Audio latency | < 100ms |
| Video latency | < 200ms |
| CPU (idle) | < 5% |
| CPU (active call) | < 30% |
| Memory | < 200MB |

### Measurement

```javascript
// In browser console
performance.mark('room-join-start');
// ... join room ...
performance.mark('room-join-end');
performance.measure('room-join', 'room-join-start', 'room-join-end');
```

## Automated Testing

### Unit Tests (PHP)

```bash
# Run PHPUnit
vendor/bin/phpunit
```

### E2E Tests (Playwright)

```bash
# Install
npm init -y && npm install -D @playwright/test
npx playwright install

# Run
npx playwright test
```

### Example E2E Test

```javascript
// tests/room.spec.js
import { test, expect } from '@playwright/test';

test('create and join room', async ({ page, context }) => {
  // User 1 creates room
  await page.goto('http://localhost:8181');
  await page.fill('#room-name', 'E2E Test');
  await page.click('#create-room-btn');
  await expect(page).toHaveURL(/\/room\.php\?code=/);
  
  const inviteUrl = await page.inputValue('#invite-link');
  
  // User 2 joins
  const page2 = await context.newPage();
  await page2.goto(inviteUrl);
  await page2.fill('#display-name', 'User 2');
  await page2.click('#join-room-btn');
  
  // Verify both see each other
  await expect(page.locator('.participant-tab')).toHaveCount(2);
  await expect(page2.locator('.participant-tab')).toHaveCount(2);
});
```

## Debugging Tips

### WebSocket Debugging

```javascript
// In browser console
const ws = new WebSocket('ws://localhost:8182');
ws.onmessage = (e) => console.log('WS:', JSON.parse(e.data));
ws.onopen = () => ws.send(JSON.stringify({type:'join',payload:{...}}));
```

### WebRTC Internals

- Chrome: `chrome://webrtc-internals`
- Firefox: `about:webrtc`

### Media Debugging

```javascript
// Check tracks
stream.getTracks().forEach(t => console.log(t.kind, t.label, t.enabled, t.readyState));

// Check stats
const pc = peerConnections.get(sessionId);
const stats = await pc.getStats();
stats.forEach(report => console.log(report.type, report));
```

## Known Test Limitations

1. **TURN Server Required**: For cross-network testing, configure TURN
2. **HTTPS Required**: For non-localhost testing, use ngrok or similar
3. **Safari Limitations**: Some screen share features limited
4. **Mobile Browsers**: Limited WebRTC support on older versions

## Windows launcher and first-run tests

These checks exercise the packaged `Grape.exe`, not only the development batch
files. Use a disposable root so the real `%LOCALAPPDATA%\Grape\app` is not
changed:

```powershell
$env:GRAPE_SFX_ROOT = Join-Path $env:TEMP ('grape-test-' + [guid]::NewGuid())
dist\Grape.exe --smoke-test
Get-Content (Join-Path $env:GRAPE_SFX_ROOT 'logs\launcher-smoke.txt')
```

| Scenario | How to run | Expected result |
|---|---|---|
| A. Clean first run | Empty `GRAPE_SFX_ROOT`, double-click `dist\Grape.exe` | Extraction progress, services start, certificate prompt (if untrusted), WebView2 opens, page loads |
| B. Valid install reopen | Run again after A | No extraction; app opens after the service checks; no duplicate PHP/Caddy/MariaDB |
| C. Interrupted extraction | Cancel the splash or kill the stub during extraction, then run again | `.payload-extracting` is present; next run re-extracts and validates required files |
| D. Missing/corrupt payload file | Delete or zero one required file under the root, run again | Bootstrap detects the incomplete payload and re-extracts; no half-installed app opens |
| E. Database first init | Empty root with no `portable\mariadb\data` | MariaDB initializes, schema/migrations run, health check passes |
| F. Untrusted certificate | Fresh Caddy CA for the test user | Prompt appears; `certutil -user` succeeds without UAC; HTTPS/WebSocket pass |
| G. Stale certificate cache | Replace the Caddy CA while cached leaf certificates remain | Launcher removes only `%APPDATA%\Caddy\certificates\local`, Caddy reissues, HTTPS chain validates |
| H. Port conflict | Hold 8181/8182/8443/33070 with another process | Failure names the stage, component, PID and process; the other process is not killed |
| I. Shutdown and retry | Close the window during startup and after Ready | Services stop once, ports are released, retry does not duplicate extraction or services |

### Validation run for 1.0.4

The packaged executable was exercised on Windows 10 x64 in November 2026:

| Check | Result |
|---|---|
| Clean extraction and `--smoke-test` | PASS; 22.9 s in the final 1.0.4 run |
| Second run without extraction | PASS; stub about 0.2 s, no extraction |
| Interrupted extraction, then rerun | PASS; partial tree was re-extracted and smoke passed |
| Zero-length required file, then rerun | PASS; bootstrap detected it and re-extracted |
| Certificate prompt and CurrentUser install | PASS; certutil exit 0, trusted=True, page loaded |
| Stale/invalid local certificate cache | PASS after the 1.0.4 guard rejected self-signed/CA entries |
| Third-party port conflict | PASS; stage/component/PID reported, holder left alive |
| Close during database startup | PASS; services stopped and ports released |
| Clean first-run UI (extraction to page) | PASS; page loaded in 30.1 s; marker 1.0.4; no service left |
| Normal auto-open and close after Ready | PASS; page loaded in 14.2 s; no owned processes or ports left |

### Validation run for 1.0.5

Version 1.0.5 fixes the blank purple window reported after 1.0.4. The page had
finished loading, but `MainForm.ShowStage(Ready)` hid the WebView2 control after
the success callback had shown it. The fix keeps the WebView2 visible on the
Ready stage and raises it above the loading overlay after navigation succeeds.

| Check | Result |
|---|---|
| Packaged clean first run | PASS; extraction completed, marker `1.0.5`, page loaded and shown |
| Existing 1.0.4 install upgraded by the SFX | PASS; marker changed to `1.0.5`, database and preferences preserved, page shown |
| Second launch after upgrade | PASS; no extraction, page shown, clean close |
| WebView2 host visibility after Ready | PASS; `Chrome_WidgetWin_1` visible and page painted |
| Close after Ready | PASS; no owned PHP/Caddy/MariaDB/WebView2 processes or ports left |

### Validation run for 1.0.6

Version 1.0.6 fixes joining a room hosted on another computer. The launcher
previously blocked the invite URL as an external navigation, so the WebView2
reported `CertificateIsInvalid` and the page was destroyed before the guest
could reach the host. Room URLs are now allowed, and the launcher asks before
trusting the host certificate.

The host publishes only its public root at `/ca.crt` (the private key never
leaves `%APPDATA%\Caddy`). On a remote room URL, the launcher downloads that
root, checks that it is a CA, that its dates are valid and that it signs the
leaf presented by the host, then offers to install it for the current Windows
user with `certutil -user`. If the root cannot be downloaded or installed, the
dialog also offers a session-only trust option. The prompt shows the host,
subject, expiry and SHA-256 thumbprint; the default button is **No**.

| Check | Result |
|---|---|
| Packaged upgrade 1.0.5 -> 1.0.6 | PASS; marker and inner version changed to 1.0.6; smoke test passed |
| User data preserved by the upgrade | PASS; `config/local.php`, sessions, WebView2 `Local State`, 215 MariaDB files and the `grape_calls` database were unchanged |
| Clean extraction in a new root | PASS; marker 1.0.6, first database initialization, HTTPS and WebSocket checks passed |
| Full UI from the packaged app | PASS; page loaded and shown after `WebView2 ready` |
| Remote room certificate prompt | PASS with a temporary self-signed CA; prompt shown, CurrentUser install succeeded, page loaded |
| `/ca.crt` from the host | PASS; HTTP 200, `application/x-x509-ca-cert`, public root only |
| Local room with a browser guest | PASS; guest joined over the host Radmin IPv4 and both sides showed 2 participants |
| Normal close | PASS; PHP, Caddy and MariaDB stopped and ports released |

Remote room access still depends on the host being reachable: both computers
must be on the same LAN/Radmin VPN, or the host must have a forwarded port. The
Windows Firewall must also allow the Caddy process on the private network; if
Windows asks, choose **Allow**. Grape does not use a central relay, so it cannot
make a host reachable when the network or firewall blocks port 8443. Codes with
8 characters are local-only; use a 12-character code for a guest on another
computer.

The final `dist\Grape.exe` SHA-256 is `6623E6C2D26391BF88A0DC5B1101348D4DB83DB12969E156518584B89B65FE01`
(457,727,887 bytes). Rebuild it whenever source files change; the hash in
`dist\Grape.txt` is authoritative for the generated file.

### Validation run for 1.0.7

Version 1.0.7 keeps the room protocol unchanged and refines startup and in-room
feedback. The SFX splash now shows only the title, `Extraindo os arquivos...`,
the percentage and Cancel, without per-file names or footer notes. The launcher
overlay shows only `Iniciando o Grape...`; technical stages remain in
`launcher.log` and in actionable failure dialogs. The room UI
uses **host** instead of **anfitrião**, and the screen-share button is fully
green while sharing, without the old green dot. The logo was reduced from
220,287 to 24,340 bytes, a 32 px favicon was added, the main font is preloaded,
static assets are cached for seven days with `stale-while-revalidate`, and the
speaking indicator now updates classes in a single animation frame instead of
re-rendering the participant list on every audio event.

| Check | Result |
|---|---|
| Packaged upgrade 1.0.6 -> 1.0.7 by the SFX | PASS; marker and `Grape.exe` version changed to 1.0.7; page loaded and shown |
| Clean SFX extraction into a new root | PASS; splash showed only the title, `Extraindo os arquivos...`, percent and Cancel; marker 1.0.7; page reached Ready |
| User data preserved | PASS; `config/local.php` hash unchanged (`9923C2D4...`), 17 rooms and 6 preference rows kept; test rooms were removed |
| Smoke test after upgrade | PASS; HTTPS, certificate and database checks passed, services stopped |
| Loading overlay | PASS; screenshot shows only `Iniciando o Grape...` and the progress bar |
| SFX splash | PASS; no per-file status, hint or footer note |
| Screen-share active state | PASS; computed color and border `rgb(78, 227, 160)`, no `.dock-dot`, 44 x 44 button |
| Host terminology in the room | PASS; badge reads `host`, no `anfitri` text remains |
| Cold home load, three runs | Transfer 127,719-127,721 bytes (was 535,984); decoded 228,650 bytes (was 619,207); TTFB 15-19 ms; load 227-293 ms; FCP 260-284 ms |
| UI detector | PASS; no findings on `index.php`, `room.php` or `room.css` |
| Normal close after Ready | PASS; PHP, Caddy and MariaDB stopped and ports released |

The cold-load transfer fell by 76.2% and the decoded payload by 63.1%, almost
entirely because the two 220 KB copies of the logo were replaced by one 24 KB
image. FCP stayed in the same range as 1.0.6 (264 ms before, 260-284 ms after;
median 272 ms), so the win is payload and memory, not a claim of faster paint.
The machine was the same 1280 x 658 WebView2 window, with cache disabled and
cleared before every run.

The final `dist\Grape.exe` SHA-256 is `4D07468067D34868A6F5CA685B0AA64F1794FA5CD387CC5A3E9CFDC3DA99FDF5`
(457,558,366 bytes). Rebuild it whenever source files change; the hash in
`dist\Grape.txt` is authoritative for the generated file.

Stage-specific diagnostics are written to `logs\launcher.log`,
`logs\start-host.log` and `logs\startup-status.txt`. A failed stage reports
the stage label, component, exit code (when available) and the log directory.
The `--smoke-test` flag starts and verifies the local stack without opening a
window, writes `logs\launcher-smoke.txt`, stops the services and returns a
non-zero exit code on failure. It still initializes the database and writes
logs, so it is not a read-only operation.

## Reporting Issues

When reporting test failures, include:
1. Browser and version
2. OS
3. Steps to reproduce
4. Console errors
5. WebRTC internals dump
6. Network conditions
7. `logs\launcher.log`, `logs\start-host.log` and `logs\startup-status.txt`