//! Ports: what the application needs from the outside world, stated in domain terms.
use super::board::{BoardPresence, FirmwareInfo, SelftestResult};
use super::counter::{KeyStatus, KeySummary};
use super::errors::DomainError;
use super::keys::PublicKey;
use super::signing::{Context, Message, SignReceipt, Signature, SigningPath};

/// Public chain data and broadcasting. Never sees keys.
pub trait ChainExplorer: Send + Sync {
    fn balance(&self, address: &str) -> Result<super::bitcoin::Balance, DomainError>;
    fn utxos(&self, address: &str) -> Result<Vec<super::bitcoin::Utxo>, DomainError>;
    /// Recent transactions touching the address, newest first.
    fn history(&self, address: &str) -> Result<Vec<super::bitcoin::HistoryItem>, DomainError>;
    /// Submits a raw transaction; returns the txid the node reports.
    fn broadcast(&self, raw_tx: &[u8]) -> Result<String, DomainError>;
}

/// Test-coin faucet (SHRINCSnet only).
pub trait Faucet: Send + Sync {
    /// Returns the funding transaction's id.
    fn request_coins(&self, address: &str) -> Result<String, DomainError>;
}

/// Finds a signing device.
pub trait DeviceDiscovery: Send + Sync {
    fn discover(&self) -> BoardPresence;
}

/// Opens a connection to a discovered device.
pub trait DeviceConnector: Send + Sync {
    fn connect(&self, presence: &BoardPresence) -> Result<Box<dyn SignerDevice>, DomainError>;
}

/// A device that holds a SHRINCS secret key and signs with it. The key never crosses this port.
pub trait SignerDevice: Send {
    fn firmware(&mut self) -> Result<FirmwareInfo, DomainError>;
    fn key_status(&mut self) -> Result<KeyStatus, DomainError>;
    fn selftest(&mut self) -> Result<SelftestResult, DomainError>;
    /// Adds a new key and makes it active; earlier keys are kept.
    fn generate_key(&mut self) -> Result<PublicKey, DomainError>;
    fn list_keys(&mut self) -> Result<Vec<KeySummary>, DomainError>;
    fn use_key(&mut self, index: u32) -> Result<PublicKey, DomainError>;
    fn sign(&mut self, message: &Message, context: &Context, path: SigningPath)
        -> Result<(Signature, SignReceipt), DomainError>;
    /// Raw exchange with the device since the last call, for display.
    fn take_transcript(&mut self) -> String;
}
