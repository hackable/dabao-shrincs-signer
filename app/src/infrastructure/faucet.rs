//! SHRINCSnet faucet: GET a challenge, solve its small proof of work, POST the claim.
//! Sends only the (public) receiving address.
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::domain::ports::Faucet;
use crate::domain::DomainError;

pub const SHRINCSNET_FAUCET: &str = "https://faucet.shrincsnet.com";

#[derive(Deserialize)]
struct Challenge {
    challenge: String,
    bits: serde_json::Value,
}

#[derive(Deserialize)]
struct Claim {
    txid: Option<String>,
    error: Option<String>,
}

pub struct ShrincsnetFaucet {
    base: String,
    agent: ureq::Agent,
}

impl ShrincsnetFaucet {
    pub fn new() -> Self {
        ShrincsnetFaucet {
            base: SHRINCSNET_FAUCET.to_string(),
            agent: ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).user_agent("dabao-shrincs-signer/0.1").build(),
        }
    }
}

/// Smallest decimal nonce with sha256("<challenge>:<nonce>") starting with `bits` zero bits.
pub fn solve(challenge: &str, bits: u32) -> String {
    (0u64..)
        .find(|n| {
            let h = Sha256::digest(format!("{}:{}", challenge, n).as_bytes());
            let lead = u128::from_be_bytes(h[..16].try_into().unwrap()).leading_zeros();
            lead >= bits
        })
        .unwrap()
        .to_string()
}

impl Faucet for ShrincsnetFaucet {
    fn request_coins(&self, address: &str) -> Result<String, DomainError> {
        let err = |e: String| DomainError::Device(format!("faucet: {}", e));
        let ch: Challenge = self
            .agent
            .get(&format!("{}/api/challenge", self.base))
            .call()
            .map_err(|e| err(e.to_string()))?
            .into_json()
            .map_err(|e| err(e.to_string()))?;
        let bits = ch.bits.as_u64().or_else(|| ch.bits.as_str().and_then(|s| s.parse().ok())).ok_or_else(|| err("bad challenge".into()))? as u32;
        let nonce = solve(&ch.challenge, bits);
        let body = serde_json::json!({ "address": address, "challenge": ch.challenge, "nonce": nonce });
        let res = self.agent.post(&format!("{}/api/claim", self.base)).send_json(body);
        let claim: Claim = match res {
            Ok(r) => r.into_json().map_err(|e| err(e.to_string()))?,
            Err(ureq::Error::Status(code, r)) => return Err(err(format!("HTTP {}: {}", code, r.into_string().unwrap_or_default()))),
            Err(e) => return Err(err(e.to_string())),
        };
        claim.txid.ok_or_else(|| err(claim.error.unwrap_or_else(|| "no txid in reply".into())))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn proof_of_work_meets_target() {
        use sha2::{Digest, Sha256};
        let n = super::solve("abc", 12);
        let h = Sha256::digest(format!("abc:{}", n).as_bytes());
        assert_eq!(h[0], 0);
        assert!(h[1] < 0x10);
    }
}
