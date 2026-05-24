use alloy::providers::Provider;
use alloy::rpc::types::Transaction;
use futures::StreamExt;
use tracing::debug;

/// Subscribe to the full pending transaction stream (Grey Paper Section 10.3).
/// Used to detect WOOFi oracle transmit() calls 200-800ms before block inclusion.
pub async fn subscribe_mempool(
    provider: &impl Provider,
    tx: tokio::sync::broadcast::Sender<Transaction>,
) -> eyre::Result<()> {
    let sub = provider.subscribe_full_pending_transactions().await?;
    let mut stream = sub.into_stream();

    while let Some(pending_tx) = stream.next().await {
        debug!(hash = ?pending_tx.hash, "Mempool tx");
        tx.send(pending_tx).ok();
    }

    Ok(())
}
