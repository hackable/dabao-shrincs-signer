use super::errors::DomainError;
use super::hex;

/// A SHRINCS public key: `pk_seed || sl_root || sf_root`, 48 bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PublicKey([u8; PublicKey::LEN]);

impl PublicKey {
    pub const LEN: usize = 48;

    pub fn from_bytes(b: &[u8]) -> Result<Self, DomainError> {
        let arr: [u8; Self::LEN] = b
            .try_into()
            .map_err(|_| DomainError::InvalidPublicKey(format!("expected {} bytes, got {}", Self::LEN, b.len())))?;
        Ok(PublicKey(arr))
    }

    pub fn from_hex(s: &str) -> Result<Self, DomainError> {
        Self::from_bytes(&hex::decode(s).ok_or_else(|| DomainError::InvalidPublicKey("not hex".into()))?)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        hex::encode(&self.0)
    }
}
