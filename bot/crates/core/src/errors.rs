use thiserror::Error;

#[derive(Error, Debug)]
pub enum ShrikeError {
    #[error("Node connection failed: {0}")]
    NodeConnection(String),

    #[error("Insufficient flash pool depth: available={available}, required={required}")]
    InsufficientDepth { available: u128, required: u128 },

    #[error("No profitable size found for pair {pair} at spread {spread_bps}bps")]
    NoProfitableSize { pair: String, spread_bps: u64 },

    #[error("Simulation reverted: {reason}")]
    SimulationRevert { reason: String },

    #[error("Trade reverted on-chain: tx={tx_hash}")]
    OnChainRevert { tx_hash: String },

    #[error("Contract is paused")]
    ContractPaused,

    #[error("Gas budget exhausted: spent={spent}, limit={limit}")]
    GasBudgetExhausted { spent: u64, limit: u64 },

    #[error("Chain halt detected: no blocks for {seconds}s")]
    ChainHalt { seconds: u64 },

    #[error("Flash source unavailable: {source:?}")]
    FlashSourceUnavailable { source: crate::types::FlashSource },

    #[error("Environment error: {0}")]
    Environment(String),

    #[error("ABI encoding/decoding error: {0}")]
    Abi(String),
}
