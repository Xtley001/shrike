use alloy::providers::{Provider, ProviderBuilder, WsConnect};
use eyre::Result;
use std::env;
use tracing::{info, warn};

/// Returns an alloy provider connected via IPC (preferred) or WebSocket (fallback).
/// IPC latency ~0.1ms; WS ~1-5ms. Never use HTTP for block subscriptions.
/// See Grey Paper Section 10.2.
pub async fn connect() -> Result<impl Provider + Clone> {
    // Try IPC first
    let ipc_path = env::var("BERA_IPC_PATH")
        .unwrap_or_else(|_| "/var/run/berachain/bera.ipc".to_string());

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

    let ws_url = env::var("BERA_WS_URL")
        .unwrap_or_else(|_| "ws://127.0.0.1:8546".to_string());

    info!(url = %ws_url, "Connecting via WebSocket");
    let provider = ProviderBuilder::new()
        .on_ws(WsConnect::new(&ws_url))
        .await
        .map_err(|e| eyre::eyre!("WebSocket connection failed: {e}"))?;

    info!("WebSocket connection established");
    Ok(provider)
}
