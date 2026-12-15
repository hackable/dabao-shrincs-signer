//! The signing domain. Pure types and rules; nothing here touches hardware or the UI.
pub mod bitcoin;
pub mod board;
pub mod counter;
pub mod errors;
pub mod hex;
pub mod keys;
pub mod ports;
pub mod signing;
pub mod transaction;
pub mod verification;

pub use board::{BoardMode, BoardPresence, FirmwareInfo, SelftestResult};
pub use counter::{CounterMode, CounterState, KeyStatus, KeySummary};
pub use errors::DomainError;
pub use keys::PublicKey;
pub use signing::{Context, Message, SignReceipt, Signature, SignatureKind, SignedMessage, SigningPath};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_and_context_rules() {
        assert!(Message::new(vec![]).is_err());
        assert!(Message::new(vec![0; Message::MAX_LEN + 1]).is_err());
        assert!(Message::new(vec![1; 32]).is_ok());
        assert!(Context::new("bitcoin/tapscript").is_ok());
        assert!(Context::new("").is_ok());
        assert!(Context::new("has space").is_err());
        assert!(Context::new(&"x".repeat(256)).is_err());
    }

    #[test]
    fn signature_shape_follows_indicator_byte() {
        let mut stateful = vec![0u8; 548];
        stateful[0] = 254;
        assert_eq!(Signature::new(stateful).unwrap().kind(), SignatureKind::Stateful { leaf_depth: 1 });
        let mut stateless = vec![0u8; 5777];
        stateless[0] = 255;
        assert_eq!(Signature::new(stateless).unwrap().kind(), SignatureKind::Stateless);
        let mut wrong = vec![0u8; 548];
        wrong[0] = 255; // says stateless but has a stateful size
        assert!(Signature::new(wrong).is_err());
        assert!(Signature::new(vec![254; 547]).is_err());
    }

    #[test]
    fn counter_accounting() {
        let c = CounterState { mode: CounterMode::Simulated, value: 7, key_base: Some(3), capacity: Some(32) };
        assert_eq!((c.used(), c.left(), c.next_leaf()), (Some(4), Some(28), Some(4)));
        let done = CounterState { value: 35, ..c.clone() };
        assert!(done.is_exhausted());
        assert_eq!(done.next_leaf(), None);
    }

    #[test]
    fn counter_must_advance_exactly_once() {
        let ok = SignReceipt { counter_before: Some(3), counter_after: Some(4), ..Default::default() };
        let skipped = SignReceipt { counter_before: Some(3), counter_after: Some(5), ..Default::default() };
        let stuck = SignReceipt { counter_before: Some(3), counter_after: Some(3), ..Default::default() };
        assert!(ok.counter_advanced_once());
        assert!(!skipped.counter_advanced_once());
        assert!(!stuck.counter_advanced_once());
    }
}
