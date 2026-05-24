use futures::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_tungstenite::{accept_async, tungstenite::Message};
use tracing::{info, warn};

/// All dashboard messages are serialised to JSON and broadcast on this channel.
/// Every connected dashboard client receives the same stream.
pub async fn run_ws_server(
    bind_addr: String,
    mut rx:    broadcast::Receiver<String>,
) -> eyre::Result<()> {
    let listener = TcpListener::bind(&bind_addr).await?;
    info!(bind = %bind_addr, "Dashboard WebSocket server listening");

    loop {
        let (stream, peer) = listener.accept().await?;
        let rx = rx.resubscribe();
        info!(peer = ?peer, "Dashboard client connected");

        tokio::spawn(async move {
            let ws = match accept_async(stream).await {
                Ok(ws) => ws,
                Err(e) => { warn!("WS handshake failed: {e}"); return; }
            };

            let (mut write, mut read) = ws.split();

            // Drain incoming (dashboard is read-only — ignore client messages)
            let _drain = tokio::spawn(async move {
                while let Some(_) = read.next().await {}
            });

            loop {
                match rx.recv().await {
                    Ok(msg) => {
                        if write.send(Message::Text(msg)).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        warn!(dropped = n, "WS broadcast channel lagged — client too slow");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }

            info!(peer = ?peer, "Dashboard client disconnected");
        });
    }
}
