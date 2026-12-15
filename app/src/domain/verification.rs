//! Domain service: independent verification of a SHRINCS signature on the host.
use super::keys::PublicKey;
use super::signing::{Context, Message, Signature};

/// SHRINCS v0.2.0 verification (crate checked against the reference vectors in ../vectors).
pub fn verify(public_key: &PublicKey, message: &Message, context: &Context, signature: &Signature) -> bool {
    shrincs::verify(message.as_bytes(), signature.as_bytes(), context.as_bytes(), public_key.as_bytes())
}
