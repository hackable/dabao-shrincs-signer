//! Spending a P2MR `OP_CHECKSHRINCS` output: the transaction, its BIP 341/342 signature message
//! with key_version 0x03 (Hashcover draft), and the witness `[signature, leaf script, c1]`.
//!
//! Pure functions: no I/O. Checked against a transaction the SHRINCSnet node accepted
//! (evidence/shrincsnet_tx_ef861e61df2599a3.hex), built with Bitcoin Core's test framework.
use sha2::{Digest, Sha256};

use super::bitcoin::{leaf_hash, P2mrOutput, TAPSCRIPT_LEAF_VERSION};
use super::errors::DomainError;

/// `OP_CHECKSHRINCS` signature messages use key_version 0x03 (draft BIP, Hashcover).
pub const KEY_VERSION_SHRINCS: u8 = 0x03;
/// SIGHASH_DEFAULT: commits to all inputs and outputs; no hash-type byte after the signature.
pub const SIGHASH_DEFAULT: u8 = 0x00;
/// Opt-in RBF, no relative lock time.
pub const SEQUENCE_RBF: u32 = 0xFFFF_FFFD;

/// A coin being spent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prevout {
    /// Transaction id as shown by explorers (big-endian hex).
    pub txid: [u8; 32],
    pub vout: u32,
    pub value_sat: u64,
    pub script_pubkey: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TxOut {
    pub value_sat: u64,
    pub script_pubkey: Vec<u8>,
}

/// An unsigned one-input spend of a SHRINCS P2MR output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spend {
    pub version: u32,
    pub input: Prevout,
    pub sequence: u32,
    pub outputs: Vec<TxOut>,
    pub lock_time: u32,
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn tagged_hash(tag: &str, data: &[u8]) -> [u8; 32] {
    let t = Sha256::digest(tag.as_bytes());
    let mut h = Sha256::new();
    h.update(t);
    h.update(t);
    h.update(data);
    h.finalize().into()
}

fn compact_size(n: usize, out: &mut Vec<u8>) {
    match n {
        0..=0xfc => out.push(n as u8),
        0xfd..=0xffff => {
            out.push(0xfd);
            out.extend_from_slice(&(n as u16).to_le_bytes());
        }
        _ => {
            out.push(0xfe);
            out.extend_from_slice(&(n as u32).to_le_bytes());
        }
    }
}

fn outpoint(p: &Prevout, out: &mut Vec<u8>) {
    let mut txid_le = p.txid;
    txid_le.reverse();
    out.extend_from_slice(&txid_le);
    out.extend_from_slice(&p.vout.to_le_bytes());
}

fn ser_outputs(outputs: &[TxOut], out: &mut Vec<u8>) {
    for o in outputs {
        out.extend_from_slice(&o.value_sat.to_le_bytes());
        compact_size(o.script_pubkey.len(), out);
        out.extend_from_slice(&o.script_pubkey);
    }
}

impl Spend {
    /// The 32-byte message the board signs: TapSighash(0x00 || SigMsg(0x00, ext_flag=1) || ext),
    /// ext = tapleaf_hash || key_version (0x03) || codesep_pos (0xffffffff).
    pub fn signature_hash(&self, leaf_script: &[u8]) -> [u8; 32] {
        let mut prevouts = Vec::new();
        outpoint(&self.input, &mut prevouts);
        let mut amounts = Vec::new();
        amounts.extend_from_slice(&self.input.value_sat.to_le_bytes());
        let mut spks = Vec::new();
        compact_size(self.input.script_pubkey.len(), &mut spks);
        spks.extend_from_slice(&self.input.script_pubkey);
        let mut outs = Vec::new();
        ser_outputs(&self.outputs, &mut outs);

        let mut m = vec![0x00]; // sighash epoch
        m.push(SIGHASH_DEFAULT);
        m.extend_from_slice(&self.version.to_le_bytes());
        m.extend_from_slice(&self.lock_time.to_le_bytes());
        m.extend_from_slice(&sha256(&prevouts));
        m.extend_from_slice(&sha256(&amounts));
        m.extend_from_slice(&sha256(&spks));
        m.extend_from_slice(&sha256(&self.sequence.to_le_bytes()));
        m.extend_from_slice(&sha256(&outs));
        m.push(2); // spend_type: ext_flag 1 (script path), no annex
        m.extend_from_slice(&0u32.to_le_bytes()); // input index
        m.extend_from_slice(&leaf_hash(TAPSCRIPT_LEAF_VERSION, leaf_script));
        m.push(KEY_VERSION_SHRINCS);
        m.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // no OP_CODESEPARATOR
        tagged_hash("TapSighash", &m)
    }

    /// Serialized transaction with the witness `[signature, leaf script, control block c1]`.
    pub fn serialize_signed(&self, signature: &[u8], leaf: &P2mrOutput) -> Vec<u8> {
        let mut t = Vec::new();
        t.extend_from_slice(&self.version.to_le_bytes());
        t.extend_from_slice(&[0x00, 0x01]); // segwit marker and flag
        compact_size(1, &mut t);
        outpoint(&self.input, &mut t);
        compact_size(0, &mut t); // empty scriptSig
        t.extend_from_slice(&self.sequence.to_le_bytes());
        compact_size(self.outputs.len(), &mut t);
        ser_outputs(&self.outputs, &mut t);
        let control_block = [TAPSCRIPT_LEAF_VERSION | 1]; // one-leaf tree: no Merkle branch
        let stack: [&[u8]; 3] = [signature, &leaf.leaf_script, &control_block];
        compact_size(stack.len(), &mut t);
        for item in stack {
            compact_size(item.len(), &mut t);
            t.extend_from_slice(item);
        }
        t.extend_from_slice(&self.lock_time.to_le_bytes());
        t
    }

    /// Transaction id (hash of the serialization without witness), big-endian hex like explorers.
    pub fn txid(&self) -> String {
        let mut t = Vec::new();
        t.extend_from_slice(&self.version.to_le_bytes());
        compact_size(1, &mut t);
        outpoint(&self.input, &mut t);
        compact_size(0, &mut t);
        t.extend_from_slice(&self.sequence.to_le_bytes());
        compact_size(self.outputs.len(), &mut t);
        ser_outputs(&self.outputs, &mut t);
        t.extend_from_slice(&self.lock_time.to_le_bytes());
        let mut id = sha256(&sha256(&t));
        id.reverse();
        super::hex::encode(&id)
    }
}

/// Outputs below this are not worth creating (policy "dust" for witness outputs).
pub const DUST_SAT: u64 = 330;

fn fee_for(outputs: &[Vec<u8>], feerate_sat_vb: f64) -> u64 {
    // non-witness: version 4 + input count 1 + outpoint 36 + scriptSig 1 + sequence 4 + output count 1
    // + per output (8 + 1 + script) + lock time 4; witness: marker/flag 2 + count 1 + signature (3 + up
    // to 1,031 bytes for this key's tree) + leaf (1 + 50) + control block (1 + 1).
    let base: u64 = 51 + outputs.iter().map(|s| 9 + s.len() as u64).sum::<u64>();
    let witness: u64 = 2 + 1 + 3 + 1031 + 1 + 50 + 1 + 1;
    ((base + (witness + 3) / 4) as f64 * feerate_sat_vb).ceil() as u64 + 1
}

/// Builds a one-input spend: `amount_sat` to `to` (or everything minus the fee if `None`), with
/// change back to `change` when it is above dust. The fee assumes the largest signature this key's
/// tree can produce. Returns the spend and its fee.
pub fn build_spend(
    input: Prevout,
    to: Vec<u8>,
    amount_sat: Option<u64>,
    change: Vec<u8>,
    feerate_sat_vb: f64,
) -> Result<(Spend, u64), DomainError> {
    let too_small = |need: u64| DomainError::InvalidMessage(format!("coin of {} sat cannot pay {} sat", input.value_sat, need));
    let outputs = match amount_sat {
        None => {
            let fee = fee_for(&[to.clone()], feerate_sat_vb);
            if input.value_sat < fee + DUST_SAT {
                return Err(too_small(fee + DUST_SAT));
            }
            vec![TxOut { value_sat: input.value_sat - fee, script_pubkey: to }]
        }
        Some(amount) => {
            if amount < DUST_SAT {
                return Err(DomainError::InvalidMessage(format!("amount must be at least {} sat", DUST_SAT)));
            }
            let fee2 = fee_for(&[to.clone(), change.clone()], feerate_sat_vb);
            if input.value_sat >= amount + fee2 + DUST_SAT {
                vec![
                    TxOut { value_sat: amount, script_pubkey: to },
                    TxOut { value_sat: input.value_sat - amount - fee2, script_pubkey: change },
                ]
            } else {
                // no change output: whatever is left over goes to the fee
                let fee1 = fee_for(&[to.clone()], feerate_sat_vb);
                if input.value_sat < amount + fee1 {
                    return Err(too_small(amount + fee1));
                }
                vec![TxOut { value_sat: amount, script_pubkey: to }]
            }
        }
    };
    let fee = input.value_sat - outputs.iter().map(|o| o.value_sat).sum::<u64>();
    Ok((Spend { version: 2, input, sequence: SEQUENCE_RBF, outputs, lock_time: 0 }, fee))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::bitcoin::{Network, P2mrOutput};
    use crate::domain::{hex, PublicKey};

    const RAW: &str = include_str!("../../../evidence/shrincsnet_tx_ef861e61df2599a3.hex");

    #[test]
    fn amount_with_change_and_send_all() {
        let input = Prevout { txid: [1; 32], vout: 0, value_sat: 100_000, script_pubkey: vec![0x52, 0x20] };
        let to = vec![0x52, 0x20, 9];
        let change = vec![0x52, 0x20, 8];
        let (s, fee) = build_spend(input.clone(), to.clone(), Some(40_000), change.clone(), 2.0).unwrap();
        assert_eq!(s.outputs.len(), 2);
        assert_eq!(s.outputs[0].value_sat, 40_000);
        assert_eq!(s.outputs[0].value_sat + s.outputs[1].value_sat + fee, 100_000);
        let (all, fee_all) = build_spend(input.clone(), to.clone(), None, change.clone(), 2.0).unwrap();
        assert_eq!(all.outputs.len(), 1);
        assert_eq!(all.outputs[0].value_sat + fee_all, 100_000);
        assert!(build_spend(input, to, Some(200_000), change, 2.0).is_err());
    }

    /// Rebuilds the transaction the SHRINCSnet node accepted (key #0 -> key #1) from its parts and
    /// checks the signature hash and every byte of the serialization.
    #[test]
    fn reproduces_the_accepted_shrincsnet_transaction() {
        let pk0 = PublicKey::from_hex("88c6e3db9bcd21a65c279696e155ab79343966dc2c0738078c3208da6857a6ad4e8d587e10384eb7d9a934abe894d7f5").unwrap();
        let from = P2mrOutput::for_shrincs_key(&pk0);
        assert_eq!(from.address(Network::Shrincsnet).unwrap(), "tb1zm4rpepef3qsfmhvzemyzyjvnk0cglj7t30t7mhxfxcudetgqu03qawp8m9");
        let mut txid = [0u8; 32];
        txid.copy_from_slice(&hex::decode("78387c317119ee84df931600c76732b764a3d02ba3c7f6d3b3f3b2bd36f8cb08").unwrap());
        let spend = Spend {
            version: 2,
            input: Prevout { txid, vout: 0, value_sat: 10_000_000, script_pubkey: from.script_pubkey() },
            sequence: SEQUENCE_RBF,
            outputs: vec![TxOut {
                value_sat: 9_999_263,
                script_pubkey: hex::decode("52206b1179287bf8ff6d7d638e9a070aaa7d73891dd963e2c4c204cc62b5201114c8").unwrap(),
            }],
            lock_time: 0,
        };
        assert_eq!(hex::encode(&spend.signature_hash(&from.leaf_script)), "5b7a39e893d3289b97bd3e53927de4e8f97e61fcdd872760c2bcbf5473bde725");
        assert_eq!(spend.txid(), "ef861e61df2599a32adeaf2b68f7e12c57c4e5ad04f299112389ef2afa02bc58");
        // the board's 628-byte signature is the first witness item of the accepted transaction
        let raw = hex::decode(RAW.trim()).unwrap();
        // version 4 + marker/flag 2 + input count 1 + outpoint 36 + scriptSig 1 + sequence 4 + output count 1
        // + value 8 + script length 1 + script 34 + witness count 1 + item length 3 = 96
        let sig = &raw[96..96 + 628];
        assert_eq!(spend.serialize_signed(sig, &from), raw);
    }
}
