//! TLS listener that feeds accepted connections into the axum router.
//!
//! Hyper's auto builder is used directly instead of axum::serve so every
//! request receives a ConnectInfo<SocketAddr> extension (the host-only APIs
//! rely on the real peer address) and WebSocket upgrades keep working.

use anyhow::Result;
use axum::extract::ConnectInfo;
use axum::Router;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt;

pub async fn run(
    listener: TcpListener,
    router: Router,
    tls: Arc<rustls::ServerConfig>,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let acceptor = TlsAcceptor::from(tls);
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                let (stream, peer) = match accepted {
                    Ok(value) => value,
                    Err(error) => {
                        tracing::warn!("falha ao aceitar conexão: {error}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                let _ = stream.set_nodelay(true);
                let acceptor = acceptor.clone();
                let router = router.clone();
                tokio::spawn(async move {
                    let tls_stream = match tokio::time::timeout(
                        Duration::from_secs(10),
                        acceptor.accept(stream),
                    )
                    .await
                    {
                        Ok(Ok(value)) => value,
                        _ => return,
                    };
                    let io = TokioIo::new(tls_stream);
                    let service = hyper::service::service_fn(move |mut request: hyper::Request<Incoming>| {
                        let router = router.clone();
                        async move {
                            request
                                .extensions_mut()
                                .insert(ConnectInfo::<SocketAddr>(peer));
                            let request = request.map(axum::body::Body::new);
                            router.oneshot(request).await
                        }
                    });
                    let builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
                    if let Err(error) = builder
                        .serve_connection_with_upgrades(io, service)
                        .await
                    {
                        let text = error.to_string();
                        if !text.contains("connection closed")
                            && !text.contains("reset by peer")
                            && !text.contains("broken pipe")
                            && !text.contains("unexpected eof")
                        {
                            tracing::debug!("conexão encerrada: {error}");
                        }
                    }
                });
            }
        }
    }
    Ok(())
}
