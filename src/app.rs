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
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, SetWindowDisplayAffinity, GA_ROOT, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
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

/// Keeps the application window out of every screen capture of this PC.
///
/// The browser captures the screen with `getDisplayMedia`, so without this the
/// window would show up as a mirror inside its own transmission.
/// `WDA_EXCLUDEFROMCAPTURE` makes Windows draw the window on screen only:
/// monitors and window capture see straight through it.
fn apply_capture_exclusion(hwnd: HWND, excluded: bool) -> std::result::Result<(), String> {
    let affinity = if excluded {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe { SetWindowDisplayAffinity(hwnd, affinity) }
        .map_err(|error| format!("não foi possível ocultar a janela da captura: {error}"))
}

/// Top-level window of the interface.
///
/// The local server keeps it so the page can toggle the exclusion over HTTP:
/// the IPC command needs an ACL entry the bundle does not reliably carry, and
/// the server already knows whether a request came from this machine.
static CAPTURE_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Applies the exclusion to the window of this process.
///
/// Called from `/api/window/capture.php`. Without a window (server-only mode or
/// a page opened in a plain browser) it reports `false` and changes nothing.
pub fn set_window_capture_exclusion(excluded: bool) -> std::result::Result<bool, String> {
    let raw = CAPTURE_WINDOW.load(Ordering::Relaxed);
    if raw == 0 {
        return Ok(false);
    }
    let hwnd = HWND(raw as *mut std::ffi::c_void);
    match apply_capture_exclusion(hwnd, excluded) {
        Ok(()) => {
            tracing::debug!("janela excluída da captura: {excluded}");
            Ok(true)
        }
        Err(error) => {
            tracing::warn!("{error}");
            Err(error)
        }
    }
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
            &format!("Não foi possível preparar a pasta de dados:\n{error}"),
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
            tracing::warn!("não foi possível salvar config.json: {error}");
        }
    }
    init_tracing(settings.debug);

    let bundle = match security::load_or_create(&paths) {
        Ok(bundle) => bundle,
        Err(error) => {
            message_box(
                "Grape",
                &format!("Não foi possível preparar o certificado HTTPS:\n{error}"),
            );
            return 1;
        }
    };

    if let Err(error) = security::write_guest_installer(&bundle) {
        tracing::warn!("não foi possível gerar o instalador de convidados: {error}");
    }

    if !args.no_ca_install && !security::trust_status(&bundle).installed {
        match security::install_ca(&bundle.ca_der) {
            Ok(()) => {
                settings.ca_installed_thumbprint = Some(bundle.thumbprint.clone());
                if let Err(error) = settings.save(&paths) {
                    tracing::warn!("não foi possível salvar config.json: {error}");
                }
            }
            Err(error) => {
                let text = format!(
                    "O certificado raiz do Grape não pôde ser instalado no repositório do usuário.\n\n{error}\n\n\
                     Sem ele o navegador interno não abre a interface. Você pode instalar manualmente:\n\
                     1. Abra {}\n\
                     2. Importe o arquivo em Autoridades de Certificação Raiz Confiáveis.\n\n\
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
                &format!("Não foi possível iniciar o servidor:\n{error}"),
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
                    "Não foi possível abrir a porta HTTPS {port}.\n\n{error}\n\n\
                     Feche outra instância do Grape ou outro programa usando essa porta."
                ),
            );
            return 1;
        }
        Err(RecvTimeoutError::Timeout) => {
            message_box("Grape", "O servidor local demorou demais para iniciar.");
            return 1;
        }
        Err(RecvTimeoutError::Disconnected) => {
            message_box("Grape", "O servidor local não iniciou.");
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
                .context("URL local inválida")?;
            // The title also identifies this window in the screen picker: a
            // host must never share Grape's own window over the call it runs.
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title(crate::WINDOW_TITLE)
                .inner_size(1280.0, 820.0)
                .min_inner_size(960.0, 620.0)
                .resizable(true)
                .center()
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
            window.set_focus()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|error| anyhow!("falha ao criar a janela: {error}"));

    let app = match result {
        Ok(app) => app,
        Err(error) => {
            message_box(
                "Grape",
                &format!("Não foi possível abrir a interface:\n{error}"),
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
                let _ = ready.send(Err(format!("certificado TLS inválido: {error}")));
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
