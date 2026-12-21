//! The binary: configuration, logging, the listener, and the reload watcher.

use std::process::ExitCode;
use std::time::Duration;

use geors_sidecar::{AppState, Config, router, spawn_watcher};
use tokio::signal::unix::{SignalKind, signal};
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("geors-sidecar: {message}");
            return ExitCode::from(2);
        }
    };
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_new(&config.log).unwrap_or_else(|_| EnvFilter::new("info")))
        .with_target(false)
        .init();

    let bind = config.bind.clone();
    let data_dir = config.data_dir.display().to_string();
    let watch = Duration::from_secs(config.watch_secs.max(1));
    let state = AppState::new(config);

    // Try once before listening, so a ready data directory serves from the
    // first request; a missing one is a warning, not an exit, because the
    // import may still be running.
    if let Err(message) = state.refresh() {
        warn!(error = %message, "starting without data; retrying every {watch:?}");
    }

    let listener = match tokio::net::TcpListener::bind(&bind).await {
        Ok(listener) => listener,
        Err(e) => {
            error!(error = %e, bind = %bind, "cannot listen");
            return ExitCode::FAILURE;
        }
    };
    info!(bind = %bind, data = %data_dir, "geors sidecar listening");

    let watcher = spawn_watcher(state.clone(), watch);
    let outcome = axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown())
        .await;
    watcher.abort();
    match outcome {
        Ok(()) => {
            info!("stopped");
            ExitCode::SUCCESS
        }
        Err(e) => {
            error!(error = %e, "the server stopped with an error");
            ExitCode::FAILURE
        }
    }
}

/// Ctrl-C or SIGTERM (what `docker stop` sends).
async fn shutdown() {
    let mut term = match signal(SignalKind::terminate()) {
        Ok(term) => term,
        Err(_) => {
            let _ = tokio::signal::ctrl_c().await;
            return;
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    info!("shutting down");
}
