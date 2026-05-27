use alloy::providers::{Provider, ProviderBuilder, WsConnect};
use eyre::Result;
use std::env;
use tracing::{info, warn, error};

/// Returns an alloy provider connected via IPC (preferred) or WebSocket (fallback).
/// IPC latency ~0.1ms; WS ~1-5ms. Never use HTTP for block subscriptions.
/// See Grey Paper §10.2.
///
/// Finding #14: BERA_WS_URL and RPC_FALLBACK_URL are required env vars — no
/// hardcoded localhost defaults. On stream termination, callers should call
/// `connect_with_fallback()` to reconnect to the backup provider seamlessly.
pub async fn connect() -> Result<impl Provider + Clone> {
    // Try IPC first — optional, no hard require (socket may not exist on all setups)
    if let Ok(ipc_path) = env::var("BERA_IPC_PATH") {
        if std::path::Path::new(&ipc_path).exists() {
            info!(path = %ipc_path, "Connecting via IPC socket");
            let provider = ProviderBuilder::new()
                .on_ipc(&ipc_path)
                .await
                .map_err(|e| eyre::eyre!("IPC connection failed: {e}"))?;
            info!("IPC connection established");
            return Ok(provider);
        }
        warn!(ipc_path = %ipc_path, "IPC socket not found, falling back to WebSocket");
    }

    // BERA_WS_URL is required — no silent localhost default (Finding #14)
    let ws_url = env::var("BERA_WS_URL")
        .map_err(|_| eyre::eyre!("BERA_WS_URL not set — required when IPC is unavailable"))?;

    info!(url = %ws_url, "Connecting via WebSocket");
    let provider = ProviderBuilder::new()
        .on_ws(WsConnect::new(&ws_url))
        .await
        .map_err(|e| eyre::eyre!("WebSocket connection failed: {e}"))?;

    info!("WebSocket connection established");
    Ok(provider)
}

/// Reconnect using RPC_FALLBACK_URL (required, Grey Paper §10.2).
/// Call this when the primary block stream ends (stream returns None) so the
/// bot seamlessly switches to the backup provider instead of exiting.
pub async fn connect_fallback() -> Result<impl Provider + Clone> {
    let fallback_url = env::var("RPC_FALLBACK_URL")
        .map_err(|_| eyre::eyre!("RPC_FALLBACK_URL not set — required for failover (Grey Paper §10.2)"))?;

    error!(url = %fallback_url, "Primary stream ended — reconnecting via fallback provider");
    let provider = ProviderBuilder::new()
        .on_ws(WsConnect::new(&fallback_url))
        .await
        .map_err(|e| eyre::eyre!("Fallback WebSocket connection failed: {e}"))?;

    info!("Fallback WebSocket connection established");
    Ok(provider)
}
