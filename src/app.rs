//! Application bootstrap: configuration, certificate trust, the HTTPS server
//! thread and the Tauri window.

use crate::config::{self, Paths, Settings};
use crate::discovery::Discovery;
use crate::http::{self, AppState};
use crate::networking::NetworkState;
use crate::preferences::PreferencesStore;
use crate::rooms::RoomStore;
use crate::security;
use crate::sessions::SessionStore;
use crate::signaling::Hub;
use crate::util;
use anyhow::{anyhow, Context, Result};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use tauri::webview::{PageLoadEvent, PermissionKind, PermissionResponse};
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetWindowDisplayAffinity, GetWindowLongW, IsWindowVisible,
    SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos, ShowWindow,
    GA_ROOT, GWL_EXSTYLE, LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_SHOW, WDA_NONE, WS_EX_LAYERED,
};

struct Args {
    server_only: bool,
    no_ca_install: bool,
    data_dir: Option<String>,
    bind: IpAddr,
    port: Option<u16>,
}

fn parse_args() -> Args {
    let mut args = Args {
        server_only: false,
        no_ca_install: false,
        data_dir: None,
        bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        port: None,
    };
    let mut iterator = std::env::args().skip(1);
    while let Some(arg) = iterator.next() {
        match arg.as_str() {
            "--server-only" => args.server_only = true,
            "--no-ca-install" => args.no_ca_install = true,
            "--data-dir" => {
                if let Some(value) = iterator.next() {
                    args.data_dir = Some(value);
                }
            }
            "--bind" => {
                if let Some(value) = iterator.next() {
                    if let Ok(address) = value.parse() {
                        args.bind = address;
                    }
                }
            }
            "--port" => {
                if let Some(value) = iterator.next() {
                    if let Ok(port) = value.parse::<u16>() {
                        if port >= 1024 {
                            args.port = Some(port);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    args
}

/// Makes sure Windows lets the app window show up in a capture.
///
/// The share itself runs in the page (`getDisplayMedia`), so this window has to
/// behave like any other: it must be visible on screen and keep `WDA_NONE`.
/// Nothing here hides it — screen shares and window shares both pick it up.
///
/// `WDA_EXCLUDEFROMCAPTURE` (or a leftover `WDA_MONITOR`) would make the window
/// invisible to captures, so it is cleared until Windows confirms `WDA_NONE`.
/// The call only works from inside the owning process, and the answer is read
/// back because `SetWindowDisplayAffinity` reports success even when nothing
/// changed.
fn ensure_capturable(hwnd: HWND) -> std::result::Result<(), String> {
    let mut current = 0u32;
    let mut last_error = String::new();
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(120));
        }
        let output = &mut current;
        if unsafe { GetWindowDisplayAffinity(hwnd, output) }.is_err() {
            last_error = "o Windows não informou a afinidade atual".to_string();
            continue;
        }
        if current == WDA_NONE.0 {
            return Ok(());
        }
        match unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE) } {
            Ok(()) => last_error = format!("o Windows manteve a afinidade {current}"),
            Err(error) => last_error = error.to_string(),
        }
    }
    let message = format!("a janela não pode ser capturada: {last_error}");
    // Shows up in the console build too, where no tracing subscriber is set.
    eprintln!("[captura] {message}");
    Err(message)
}

/// Reads the affinity Windows currently reports for the window.
///
/// `0` (WDA_NONE) means the window is visible to screen and window captures.
pub fn current_capture_affinity() -> u32 {
    let raw = CAPTURE_WINDOW.load(Ordering::Relaxed);
    if raw == 0 {
        return u32::MAX;
    }
    let mut current = 0u32;
    match unsafe { GetWindowDisplayAffinity(HWND(raw as *mut std::ffi::c_void), &mut current) } {
        Ok(()) => current,
        Err(_) => u32::MAX,
    }
}

/// Top-level window of the interface.
///
/// The local server keeps it so the page can ask over HTTP: the IPC command
/// needs an ACL entry the bundle does not reliably carry, and the server
/// already knows whether a request came from this machine.
static CAPTURE_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Confirms to the page that the window can be captured.
///
/// Called from `/api/window/capture.php`. Without a window (server-only mode or
/// a page opened in a plain browser) it reports `false` and changes nothing.
pub fn ensure_window_capturable() -> std::result::Result<bool, String> {
    let raw = CAPTURE_WINDOW.load(Ordering::Relaxed);
    if raw == 0 {
        return Ok(false);
    }
    let hwnd = HWND(raw as *mut std::ffi::c_void);
    match ensure_capturable(hwnd) {
        Ok(()) => {
            tracing::debug!("janela disponível para captura (afinidade 0)");
            Ok(true)
        }
        Err(error) => {
            tracing::warn!("{error}");
            Err(error)
        }
    }
}
/// Chromium draws the "sharing your screen" strip in its own top-level
/// window, owned by the WebView2 process. Keeping the browser picker means
/// that strip appears over the page while sharing; hide it without ever
/// touching the window that hosts the interface.
///
/// The match is intentionally narrow: a small `Chrome_WidgetWin_*` top-level
/// window of a WebView2 process whose title names the local address and the
/// active capture. Grape's window is a `Tauri Window` and the page itself
/// lives in a child window, so neither can satisfy it.
fn hide_webview_sharing_bar() {
    use windows::core::BOOL;
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, ShowWindow, SW_HIDE,
    };

    unsafe extern "system" fn hide_bar(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut class = [0u16; 64];
        let class_len = GetClassNameW(hwnd, &mut class);
        if class_len <= 0 {
            return BOOL(1);
        }
        let class = String::from_utf16_lossy(&class[..class_len as usize]);
        if !class.starts_with("Chrome_WidgetWin_") {
            return BOOL(1);
        }
        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return BOOL(1);
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        // The strip is a slim, floating bar. The picker and the page are
        // much larger, so this alone already keeps them out of reach.
        if !(120..=1000).contains(&width) || !(24..=200).contains(&height) {
            return BOOL(1);
        }
        let mut title = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title);
        if title_len <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&title[..title_len as usize]).to_lowercase();
        if !title.contains("localhost")
            || !(title.contains("compartilh") || title.contains("sharing"))
        {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if !is_webview_process(pid) {
            return BOOL(1);
        }
        let _ = ShowWindow(hwnd, SW_HIDE);
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(hide_bar), LPARAM(0));
    }
}

/// True when the window belongs to an Edge WebView2 process.
unsafe fn is_webview_process(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return false;
    }
    let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return false;
    };
    let mut path = [0u16; 260];
    let mut len = path.len() as u32;
    let queried = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_WIN32,
        windows::core::PWSTR(path.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(handle);
    if !queried {
        return false;
    }
    String::from_utf16_lossy(&path[..len as usize])
        .to_ascii_lowercase()
        .ends_with("\\msedgewebview2.exe")
}

/// Watches for the sharing strip while the app is open. The strip only
/// exists while a capture is running, so the loop is idle in practice.
fn watch_webview_sharing_bar() {
    loop {
        hide_webview_sharing_bar();
        std::thread::sleep(Duration::from_millis(700));
    }
}

/// Keeps the window capturable for as long as the app runs.
///
/// A window that stayed out of captures (`WDA_EXCLUDEFROMCAPTURE`, or a
/// program hooking the app) would simply be missing from a screen share, with
/// no visible reason, so the affinity is checked often enough to fix it before
/// anyone starts sharing.
fn watch_capture_affinity() {
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let raw = CAPTURE_WINDOW.load(Ordering::Relaxed);
        if raw != 0 {
            let _ = ensure_capturable(HWND(raw as *mut std::ffi::c_void));
        }
    }
}

static ENTRANCE_STARTED: AtomicBool = AtomicBool::new(false);

/// Reveals the window with our own fade instead of `AnimateWindow`, so the
/// intro plays even when Windows animations are disabled. The window stays
/// hidden while the page loads, which also removes the blank first frame.
fn play_entrance(window: WebviewWindow) {
    if ENTRANCE_STARTED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    std::thread::spawn(move || {
        let Ok(handle) = window.hwnd() else {
            let _ = window.show();
            return;
        };
        let child = HWND(handle.0 as *mut std::ffi::c_void);
        let root = unsafe { GetAncestor(child, GA_ROOT) };
        let hwnd = if root.0.is_null() { child } else { root };

        // Tauri resets the extended styles while showing the window and the
        // layered attribute cannot be applied during that. Show the HWND
        // directly instead, with alpha zero already set, so the very first
        // frame is invisible and there is something for the fade to reveal.
        let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
        let style = style | WS_EX_LAYERED.0 as i32;
        unsafe {
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, style);
        }

        // If this machine refuses layered windows, keep the window visible
        // instead of risking an invisible app.
        let alpha_zero = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA) };
        if alpha_zero.is_err() {
            unsafe {
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as i32));
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = window.set_focus();
            return;
        }

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = window.set_focus();

        // Tauri queues show() on its event loop, so the fade must not start
        // before the HWND is really on screen or it would finish invisibly.
        let deadline = Instant::now() + Duration::from_millis(1500);
        while !unsafe { IsWindowVisible(hwnd).as_bool() } {
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        // A window shown just now can still skip its first paint; give the
        // WebView a moment at alpha zero so the reveal starts rendered.
        std::thread::sleep(Duration::from_millis(60));

        let _ = window.eval(
            "document.documentElement.classList.add('is-launching'); clearTimeout(window.__grapeLaunchTimer); window.__grapeLaunchTimer=setTimeout(function(){document.documentElement.classList.remove('is-launching');},1100);",
        );

        let start = Instant::now();
        let duration = Duration::from_millis(280);
        loop {
            let t = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
            }
            if t >= 1.0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }

        // Layering costs an extra composition pass; drop it as soon as the
        // window is opaque so calls and video keep the fast path.
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as i32));
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        // Whatever the styles above did or another program changed, the window
        // has to stay capturable once it is on screen.
        let _ = ensure_capturable(hwnd);
    });
}

fn init_tracing(debug: bool) {
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| {
        if debug {
            "grape=debug,info".to_string()
        } else {
            "grape=warn".to_string()
        }
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn message_box(title: &str, text: &str) {
    eprintln!("{title}: {text}");
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let caption = HSTRING::from(title);
        let body = HSTRING::from(text);
        unsafe {
            MessageBoxW(
                None,
                windows::core::PCWSTR(body.as_ptr()),
                windows::core::PCWSTR(caption.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

/// Returns a process exit code.
pub fn run() -> i32 {
    let args = parse_args();
    let paths = Paths::resolve(args.data_dir.as_deref());
    if let Err(error) = paths.ensure() {
        message_box(
            "Grape",
            &format!("NÃ£o foi possÃ­vel preparar a pasta de dados:\n{error}"),
        );
        return 1;
    }
    let mut settings = Settings::load(&paths);
    if let Some(port) = args.port {
        settings.https_port = port;
    }
    // Never start with a source or encoder that no longer exists on this PC.
    if settings.screen.sanitize() {
        if let Err(error) = settings.save(&paths) {
            tracing::warn!("nÃ£o foi possÃ­vel salvar config.json: {error}");
        }
    }
    init_tracing(settings.debug);

    let bundle = match security::load_or_create(&paths) {
        Ok(bundle) => bundle,
        Err(error) => {
            message_box(
                "Grape",
                &format!("NÃ£o foi possÃ­vel preparar o certificado HTTPS:\n{error}"),
            );
            return 1;
        }
    };

    if let Err(error) = security::write_guest_installer(&bundle) {
        tracing::warn!("nÃ£o foi possÃ­vel gerar o instalador de convidados: {error}");
    }

    if !args.no_ca_install && !security::trust_status(&bundle).installed {
        match security::install_ca(&bundle.ca_der) {
            Ok(()) => {
                settings.ca_installed_thumbprint = Some(bundle.thumbprint.clone());
                if let Err(error) = settings.save(&paths) {
                    tracing::warn!("nÃ£o foi possÃ­vel salvar config.json: {error}");
                }
            }
            Err(error) => {
                let text = format!(
                    "O certificado raiz do Grape nÃ£o pÃ´de ser instalado no repositÃ³rio do usuÃ¡rio.\n\n{error}\n\n\
                     Sem ele o navegador interno nÃ£o abre a interface. VocÃª pode instalar manualmente:\n\
                     1. Abra {}\n\
                     2. Importe o arquivo em Autoridades de CertificaÃ§Ã£o Raiz ConfiÃ¡veis.\n\n\
                     Para iniciar mesmo assim, use --no-ca-install.",
                    bundle.cert_path.display()
                );
                message_box("Grape - certificado", &text);
                return 1;
            }
        }
    }

    let network = Arc::new(NetworkState::new());
    network.refresh();
    let rooms = Arc::new(RoomStore::new());
    let sessions = Arc::new(SessionStore::load(&paths));
    let preferences = Arc::new(PreferencesStore::load(&paths));
    let settings = Arc::new(Mutex::new(settings));
    let hub = Arc::new(Hub::new(rooms.clone()));
    let discovery = Arc::new(Discovery::new(
        network.clone(),
        rooms.clone(),
        settings.clone(),
        paths.clone(),
    ));
    let port = settings
        .lock()
        .map(|value| value.https_port)
        .unwrap_or(config::DEFAULT_HTTPS_PORT);
    let state = Arc::new(AppState {
        paths: paths.clone(),
        rooms: rooms.clone(),
        sessions: sessions.clone(),
        preferences: preferences.clone(),
        settings: settings.clone(),
        network,
        discovery,
        hub: hub.clone(),
        security: bundle,
        https_port: port,
        started_at: util::now_secs(),
    });

    let (ready_tx, ready_rx) = mpsc::channel::<std::result::Result<u16, String>>();
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let server_state = state.clone();
    let bind = args.bind;
    let server_thread = std::thread::Builder::new()
        .name("grape-server".to_string())
        .spawn(move || {
            if let Err(error) = run_server(server_state, bind, shutdown_rx, ready_tx) {
                tracing::error!("servidor encerrado: {error}");
            }
        });
    let server_thread = match server_thread {
        Ok(thread) => thread,
        Err(error) => {
            message_box(
                "Grape",
                &format!("NÃ£o foi possÃ­vel iniciar o servidor:\n{error}"),
            );
            return 1;
        }
    };

    match ready_rx.recv_timeout(Duration::from_secs(20)) {
        Ok(Ok(bound_port)) => {
            tracing::info!(
                "Grape {} em https://localhost:{bound_port}",
                config::APP_VERSION
            );
            if args.server_only {
                println!(
                    "Grape {}: https://localhost:{bound_port}",
                    config::APP_VERSION
                );
                loop {
                    std::thread::park();
                }
            }
        }
        Ok(Err(error)) => {
            message_box(
                "Grape",
                &format!(
                    "NÃ£o foi possÃ­vel abrir a porta HTTPS {port}.\n\n{error}\n\n\
                     Feche outra instÃ¢ncia do Grape ou outro programa usando essa porta."
                ),
            );
            return 1;
        }
        Err(RecvTimeoutError::Timeout) => {
            message_box("Grape", "O servidor local demorou demais para iniciar.");
            return 1;
        }
        Err(RecvTimeoutError::Disconnected) => {
            message_box("Grape", "O servidor local nÃ£o iniciou.");
            return 1;
        }
    }

    let exit_sessions = sessions.clone();
    let exit_preferences = preferences.clone();
    let exit_shutdown = shutdown_tx.clone();
    let window_paths = paths.clone();
    let result = tauri::Builder::default()
        .setup(move |app| {
            let url: tauri::Url = format!("https://localhost:{port}")
                .parse()
                .context("URL local invÃ¡lida")?;
            // The title also identifies this window in the screen picker: a
            // host must never share Grape's own window over the call it runs.
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title(crate::WINDOW_TITLE)
                .inner_size(1280.0, 820.0)
                .min_inner_size(960.0, 620.0)
                .resizable(true)
                .center()
                .visible(false)
                .on_page_load(|window, payload| {
                    if payload.event() == PageLoadEvent::Finished {
                        play_entrance(window);
                    }
                })
                .data_directory(window_paths.data.join("webview"))
                // The share itself runs in the page (`getDisplayMedia`), which
                // opens WebView2's own picker, so the display permission has to
                // be answered here: the window only asks React-free pages.
                .on_permission_request(|_webview, kind| match kind {
                    PermissionKind::Microphone
                    | PermissionKind::Camera
                    | PermissionKind::ClipboardRead
                    | PermissionKind::DisplayCapture => PermissionResponse::Allow,
                    _ => PermissionResponse::Default,
                })
                .build()?;
            // Remember the top-level window: Tauri may hand out the WebView
            // child handle, and the capture affinity only applies to the root.
            let hwnd = window
                .hwnd()
                .map(|handle| {
                    let child = HWND(handle.0 as *mut std::ffi::c_void);
                    let root = unsafe { GetAncestor(child, GA_ROOT) };
                    if root.0.is_null() { child } else { root }
                })
                .map(|handle| handle.0 as isize)
                .unwrap_or(0);
            CAPTURE_WINDOW.store(hwnd, Ordering::Relaxed);
            // The window must be capturable from the start, whatever a previous
            // run or another program left behind.
            if hwnd != 0 {
                if let Err(error) = ensure_capturable(HWND(hwnd as *mut std::ffi::c_void)) {
                    tracing::warn!("{error}");
                }
            }
            std::thread::spawn(watch_webview_sharing_bar);
            std::thread::spawn(watch_capture_affinity);
            // If the page never reports a finished load, reveal the window
            // anyway instead of leaving it hidden forever.
            let fallback = window.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                play_entrance(fallback);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|error| anyhow!("falha ao criar a janela: {error}"));

    let app = match result {
        Ok(app) => app,
        Err(error) => {
            message_box(
                "Grape",
                &format!("NÃ£o foi possÃ­vel abrir a interface:\n{error}"),
            );
            let _ = shutdown_tx.send(true);
            return 1;
        }
    };

    app.run(move |_handle, event| {
        if let tauri::RunEvent::Exit = event {
            CAPTURE_WINDOW.store(0, Ordering::Relaxed);
            let _ = exit_shutdown.send(true);
            exit_sessions.save_now();
            exit_preferences.save_now();
        }
    });
    let _ = shutdown_tx.send(true);
    sessions.save_now();
    preferences.save_now();
    let _ = server_thread.join();
    0
}

fn run_server(
    state: Arc<AppState>,
    bind: IpAddr,
    shutdown: tokio::sync::watch::Receiver<bool>,
    ready: mpsc::Sender<std::result::Result<u16, String>>,
) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("grape-worker")
        .enable_all()
        .build()
        .context("criar runtime")?;
    runtime.block_on(async move {
        let port = state.https_port;
        let listener = match tokio::net::TcpListener::bind((bind, port)).await {
            Ok(listener) => listener,
            Err(error) => {
                let _ = ready.send(Err(error.to_string()));
                return Ok::<(), anyhow::Error>(());
            }
        };
        let tls = match security::server_config(&state.security) {
            Ok(config) => config,
            Err(error) => {
                let _ = ready.send(Err(format!("certificado TLS invÃ¡lido: {error}")));
                return Ok(());
            }
        };
        let router = http::router(state.clone());
        let _ = ready.send(Ok(port));

        let discovery = state.discovery.clone();
        tokio::spawn(async move {
            discovery.run().await;
        });
        let hub = state.hub.clone();
        tokio::spawn(async move {
            hub.heartbeat_loop().await;
        });

        let sessions = state.sessions.clone();
        let preferences = state.preferences.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(5));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                sessions.purge_expired();
                sessions.save_if_dirty();
                preferences.save_if_dirty();
            }
        });

        crate::server::run(listener, router, tls, shutdown).await
    })?;
    Ok(())
}
