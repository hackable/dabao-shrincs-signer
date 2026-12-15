use super::keys::PublicKey;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CounterMode {
    /// Development: a rewritable RRAM slot standing in for the counter.
    Simulated,
    /// The Baochip's hardware one-way counter: it can only go up.
    OneWay,
}

/// The signer's state: the counter value and where the current key started.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CounterState {
    pub mode: CounterMode,
    pub value: u64,
    pub key_base: Option<u64>,
    pub capacity: Option<u64>,
}

impl CounterState {
    /// One-time keys used by the current key (never more than its capacity).
    pub fn used(&self) -> Option<u64> {
        let (base, cap) = (self.key_base?, self.capacity?);
        Some(self.value.saturating_sub(base).min(cap))
    }

    pub fn left(&self) -> Option<u64> {
        Some(self.capacity? - self.used()?)
    }

    /// The one-time key the next stateful signature will use, if any are left.
    pub fn next_leaf(&self) -> Option<u64> {
        let used = self.used()?;
        (used < self.capacity?).then_some(used)
    }

    pub fn is_exhausted(&self) -> bool {
        self.left() == Some(0)
    }
}

/// Everything the device says about its active key.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeyStatus {
    pub public_key: Option<PublicKey>,
    pub counter: Option<CounterState>,
    /// Index of the active key and how many keys the device holds.
    pub active: Option<(u32, u32)>,
    /// A note from the device, e.g. "no key stored".
    pub note: Option<String>,
}

/// One of the device's keys, all derived from one master seed. Keys are never deleted, so coins
/// on an older key's address stay spendable.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeySummary {
    pub index: u32,
    /// First 16 bytes of the public key.
    pub fingerprint: String,
    pub base: u64,
    pub used: u64,
    pub left: u64,
    pub active: bool,
}
