//! The Bitcoin side of a SHRINCS key: the script that locks coins to it and the P2MR address.
//!
//! Hashcover `OP_CHECKSHRINCS` (draft BIP, opcode 0xd2) in a tapscript leaf (version 0xc0):
//!   script = PUSH48 <48-byte SHRINCS public key> OP_CHECKSHRINCS
//! P2MR (BIP 360): a Taproot-style script tree with no key path. A one-leaf tree's Merkle root is the
//! leaf hash; scriptPubKey = OP_2 <32-byte root>; the address is bech32m, witness version 2.
use bech32::{segwit, Hrp};
use sha2::{Digest, Sha256};

use super::errors::DomainError;
use super::keys::PublicKey;

pub const OP_CHECKSHRINCS: u8 = 0xd2;
pub const TAPSCRIPT_LEAF_VERSION: u8 = 0xc0;
const P2MR_WITNESS_VERSION: u8 = 2;

/// Which Bitcoin network an address is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Network {
    /// SHRINCSnet, the prototype signet that enforces the Hashcover rules (prefix tb).
    Shrincsnet,
    /// Mainnet prefix, used only to check against BIP 360's test vectors.
    Mainnet,
}

impl Network {
    fn hrp(self) -> Hrp {
        match self {
            Network::Shrincsnet => Hrp::parse("tb").unwrap(),
            Network::Mainnet => Hrp::parse("bc").unwrap(),
        }
    }
}

fn tagged_hash(tag: &str, parts: &[&[u8]]) -> [u8; 32] {
    let t = Sha256::digest(tag.as_bytes());
    let mut h = Sha256::new();
    h.update(t);
    h.update(t);
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

fn compact_size(n: usize) -> Vec<u8> {
    match n {
        0..=0xfc => vec![n as u8],
        0xfd..=0xffff => {
            let mut v = vec![0xfd];
            v.extend_from_slice(&(n as u16).to_le_bytes());
            v
        }
        _ => {
            let mut v = vec![0xfe];
            v.extend_from_slice(&(n as u32).to_le_bytes());
            v
        }
    }
}

/// `TaggedHash("TapLeaf", leaf_version || compact_size(len) || script)`.
pub fn leaf_hash(leaf_version: u8, script: &[u8]) -> [u8; 32] {
    tagged_hash("TapLeaf", &[&[leaf_version], &compact_size(script.len()), script])
}

/// The tapscript leaf that locks coins to a SHRINCS key.
pub fn checkshrincs_script(pk: &PublicKey) -> Vec<u8> {
    let mut s = Vec::with_capacity(50);
    s.push(PublicKey::LEN as u8); // direct push of 48 bytes (0x30)
    s.extend_from_slice(pk.as_bytes());
    s.push(OP_CHECKSHRINCS);
    s
}

/// A P2MR output with a single leaf.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct P2mrOutput {
    pub leaf_script: Vec<u8>,
    pub merkle_root: [u8; 32],
}

impl P2mrOutput {
    pub fn single_leaf(leaf_version: u8, script: Vec<u8>) -> Self {
        let merkle_root = leaf_hash(leaf_version, &script);
        P2mrOutput { leaf_script: script, merkle_root }
    }

    pub fn for_shrincs_key(pk: &PublicKey) -> Self {
        Self::single_leaf(TAPSCRIPT_LEAF_VERSION, checkshrincs_script(pk))
    }

    /// OP_2 OP_PUSHBYTES_32 <root>
    pub fn script_pubkey(&self) -> Vec<u8> {
        let mut s = vec![0x52, 0x20];
        s.extend_from_slice(&self.merkle_root);
        s
    }

    pub fn address(&self, network: Network) -> Result<String, DomainError> {
        segwit::encode(network.hrp(), bech32::Fe32::try_from(P2MR_WITNESS_VERSION).unwrap(), &self.merkle_root)
            .map_err(|e| DomainError::InvalidPublicKey(format!("address encoding failed: {}", e)))
    }
}

/// The scriptPubKey an address pays to (any segwit version), checking the network prefix.
pub fn script_pubkey_for_address(address: &str, network: Network) -> Result<Vec<u8>, DomainError> {
    let (hrp, version, program) = segwit::decode(address.trim())
        .map_err(|e| DomainError::InvalidMessage(format!("not a valid address: {}", e)))?;
    if hrp != network.hrp() {
        return Err(DomainError::InvalidMessage(format!("address is for another network ({})", hrp)));
    }
    let v = version.to_u8();
    let mut spk = vec![if v == 0 { 0x00 } else { 0x50 + v }, program.len() as u8];
    spk.extend_from_slice(&program);
    Ok(spk)
}

/// An unspent coin at an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utxo {
    pub txid: [u8; 32],
    pub vout: u32,
    pub value_sat: u64,
    pub confirmed: bool,
}

/// One transaction touching an address, from that address's point of view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryItem {
    pub txid: String,
    pub net_sat: i64,
    pub confirmed: bool,
    pub block_time: Option<u64>,
}

/// Coins at an address, in satoshis.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Balance {
    pub confirmed_sat: i64,
    pub unconfirmed_sat: i64,
    pub tx_count: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::hex;

    #[test]
    fn bip360_single_leaf_vector() {
        // bip-0360/ref-impl/common/tests/data/p2mr_construction.json, "p2mr_single_leaf_script_tree"
        let script = hex::decode("20b617298552a72ade070667e86ca63b8f5789a9fe8731ef91202a91c9f3459007ac").unwrap();
        let out = P2mrOutput::single_leaf(0xc0, script);
        assert_eq!(hex::encode(&out.merkle_root), "c525714a7f49c28aedbbba78c005931a81c234b2f6c99a73e4d06082adc8bf2b");
        assert_eq!(hex::encode(&out.script_pubkey()), "5220c525714a7f49c28aedbbba78c005931a81c234b2f6c99a73e4d06082adc8bf2b");
        assert_eq!(out.address(Network::Mainnet).unwrap(), "bc1zc5jhzjnlf8pg4mdmhfuvqpvnr2quyd9j7mye5uly6psg9twghu4ssr0v9k");
    }

    #[test]
    fn address_round_trips_to_script_pubkey() {
        let pk = PublicKey::from_bytes(&[7u8; 48]).unwrap();
        let out = P2mrOutput::for_shrincs_key(&pk);
        let addr = out.address(Network::Shrincsnet).unwrap();
        assert_eq!(script_pubkey_for_address(&addr, Network::Shrincsnet).unwrap(), out.script_pubkey());
        assert!(script_pubkey_for_address(&addr, Network::Mainnet).is_err());
    }

    #[test]
    fn shrincs_leaf_and_shrincsnet_address() {
        let pk = PublicKey::from_bytes(&[7u8; 48]).unwrap();
        let out = P2mrOutput::for_shrincs_key(&pk);
        assert_eq!(out.leaf_script.len(), 50);
        assert_eq!((out.leaf_script[0], out.leaf_script[49]), (0x30, 0xd2));
        assert!(out.address(Network::Shrincsnet).unwrap().starts_with("tb1z"));
    }
}

#[cfg(test)]
mod cross_check {
    use super::*;
    use crate::domain::hex;

    /// Same address as Bitcoin Core's functional-test framework (host/shrincsnet_spend.py) for the
    /// board's key #0.
    #[test]
    fn matches_core_test_framework_for_board_key_0() {
        let pk = PublicKey::from_bytes(&hex::decode("88c6e3db9bcd21a65c279696e155ab79343966dc2c0738078c3208da6857a6ad4e8d587e10384eb7d9a934abe894d7f5").unwrap()).unwrap();
        assert_eq!(P2mrOutput::for_shrincs_key(&pk).address(Network::Shrincsnet).unwrap(), "tb1zm4rpepef3qsfmhvzemyzyjvnk0cglj7t30t7mhxfxcudetgqu03qawp8m9");
    }
}
