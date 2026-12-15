//! Read-only SHRINCSnet explorer (Esplora API). Sends only public addresses; never keys.
use std::time::Duration;

use serde::Deserialize;

use crate::domain::bitcoin::{Balance, HistoryItem, Utxo};
use crate::domain::hex;
use crate::domain::ports::ChainExplorer;
use crate::domain::DomainError;

pub const SHRINCSNET_API: &str = "https://mempool.shrincsnet.com/api";
pub const SHRINCSNET_WEB: &str = "https://mempool.shrincsnet.com";

#[derive(Deserialize)]
struct Stats {
    funded_txo_sum: i64,
    spent_txo_sum: i64,
    tx_count: u64,
}

#[derive(Deserialize)]
struct UtxoStatus {
    confirmed: bool,
}

#[derive(Deserialize)]
struct UtxoJson {
    txid: String,
    vout: u32,
    value: u64,
    status: UtxoStatus,
}

#[derive(Deserialize)]
struct TxOutJson {
    scriptpubkey_address: Option<String>,
    value: i64,
}

#[derive(Deserialize)]
struct TxInJson {
    prevout: Option<TxOutJson>,
}

#[derive(Deserialize)]
struct TxStatusJson {
    confirmed: bool,
    block_time: Option<u64>,
}

#[derive(Deserialize)]
struct TxJson {
    txid: String,
    vin: Vec<TxInJson>,
    vout: Vec<TxOutJson>,
    status: TxStatusJson,
}

#[derive(Deserialize)]
struct AddressInfo {
    chain_stats: Stats,
    mempool_stats: Stats,
}

pub struct Esplora {
    base: String,
    agent: ureq::Agent,
}

impl Esplora {
    pub fn shrincsnet() -> Self {
        Esplora {
            base: SHRINCSNET_API.to_string(),
            agent: ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).user_agent("dabao-shrincs-signer/0.1").build(),
        }
    }
}

impl ChainExplorer for Esplora {
    fn balance(&self, address: &str) -> Result<Balance, DomainError> {
        let url = format!("{}/address/{}", self.base, address);
        let info: AddressInfo = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| DomainError::Device(format!("explorer request failed: {}", e)))?
            .into_json()
            .map_err(|e| DomainError::Device(format!("explorer reply not understood: {}", e)))?;
        Ok(Balance {
            confirmed_sat: info.chain_stats.funded_txo_sum - info.chain_stats.spent_txo_sum,
            unconfirmed_sat: info.mempool_stats.funded_txo_sum - info.mempool_stats.spent_txo_sum,
            tx_count: info.chain_stats.tx_count + info.mempool_stats.tx_count,
        })
    }

    fn utxos(&self, address: &str) -> Result<Vec<Utxo>, DomainError> {
        let url = format!("{}/address/{}/utxo", self.base, address);
        let list: Vec<UtxoJson> = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| DomainError::Device(format!("explorer request failed: {}", e)))?
            .into_json()
            .map_err(|e| DomainError::Device(format!("explorer reply not understood: {}", e)))?;
        list.into_iter()
            .map(|u| {
                let b = hex::decode(&u.txid).filter(|b| b.len() == 32).ok_or_else(|| DomainError::Device("bad txid from explorer".into()))?;
                let mut txid = [0u8; 32];
                txid.copy_from_slice(&b);
                Ok(Utxo { txid, vout: u.vout, value_sat: u.value, confirmed: u.status.confirmed })
            })
            .collect()
    }

    fn history(&self, address: &str) -> Result<Vec<HistoryItem>, DomainError> {
        let url = format!("{}/address/{}/txs", self.base, address);
        let txs: Vec<TxJson> = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| DomainError::Device(format!("explorer request failed: {}", e)))?
            .into_json()
            .map_err(|e| DomainError::Device(format!("explorer reply not understood: {}", e)))?;
        Ok(txs
            .into_iter()
            .map(|t| {
                let mine = |o: &TxOutJson| o.scriptpubkey_address.as_deref() == Some(address);
                let received: i64 = t.vout.iter().filter(|o| mine(o)).map(|o| o.value).sum();
                let spent: i64 = t.vin.iter().filter_map(|i| i.prevout.as_ref()).filter(|o| mine(o)).map(|o| o.value).sum();
                HistoryItem { txid: t.txid, net_sat: received - spent, confirmed: t.status.confirmed, block_time: t.status.block_time }
            })
            .collect())
    }

    fn broadcast(&self, raw_tx: &[u8]) -> Result<String, DomainError> {
        let url = format!("{}/tx", self.base);
        match self.agent.post(&url).set("Content-Type", "text/plain").send_string(&hex::encode(raw_tx)) {
            Ok(r) => r.into_string().map(|s| s.trim().to_string()).map_err(|e| DomainError::Device(e.to_string())),
            Err(ureq::Error::Status(code, r)) => {
                Err(DomainError::Device(format!("node rejected the transaction (HTTP {}): {}", code, r.into_string().unwrap_or_default())))
            }
            Err(e) => Err(DomainError::Device(format!("broadcast failed: {}", e))),
        }
    }
}
