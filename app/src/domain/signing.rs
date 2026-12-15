use super::errors::DomainError;
use super::hex;
use super::keys::PublicKey;

/// What gets signed. SHRINCS accepts any length; the board's console limits it to 1..=1024 bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Message(Vec<u8>);

impl Message {
    pub const MAX_LEN: usize = 1024;

    pub fn new(bytes: Vec<u8>) -> Result<Self, DomainError> {
        if bytes.is_empty() || bytes.len() > Self::MAX_LEN {
            return Err(DomainError::InvalidMessage(format!("must be 1 to {} bytes", Self::MAX_LEN)));
        }
        Ok(Message(bytes))
    }

    pub fn from_hex(s: &str) -> Result<Self, DomainError> {
        Self::new(hex::decode(s.trim()).ok_or_else(|| DomainError::InvalidMessage("not hex".into()))?)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        hex::encode(&self.0)
    }
}

/// The SHRINCS context string. Signatures only verify under the same context, which stops a
/// signature for one protocol being replayed in another (Hashcover uses "bitcoin/tapscript").
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Context(String);

impl Context {
    pub const MAX_LEN: usize = 255;
    pub const BITCOIN_TAPSCRIPT: &'static str = "bitcoin/tapscript";

    /// The empty context is allowed. Whitespace is not, so the context stays one console token.
    pub fn new(s: &str) -> Result<Self, DomainError> {
        if s.len() > Self::MAX_LEN {
            return Err(DomainError::InvalidContext(format!("at most {} bytes", Self::MAX_LEN)));
        }
        if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(DomainError::InvalidContext("no spaces or control characters".into()));
        }
        Ok(Context(s.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// How the board should sign.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SigningPath {
    /// One-time key selected by the counter (small signature).
    Stateful,
    /// Same, with a pause after the counter commit: for demonstrating a pulled cable.
    StatefulWithPause,
    /// SLH-DSA fallback: no counter, larger signature.
    Stateless,
}

impl SigningPath {
    pub fn parse(s: &str) -> Self {
        match s {
            "stateless" => SigningPath::Stateless,
            "slow" => SigningPath::StatefulWithPause,
            _ => SigningPath::Stateful,
        }
    }

    pub fn uses_counter(self) -> bool {
        !matches!(self, SigningPath::Stateless)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SignatureKind {
    /// Leaf depth in the stateful tree (1 = first, smallest signature).
    Stateful { leaf_depth: u8 },
    Stateless,
}

/// A SHRINCS signature, checked for a shape the spec allows (v0.2.0 sizes).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Signature(Vec<u8>);

impl Signature {
    pub const STATELESS_LEN: usize = 5777;
    pub const STATEFUL_MIN_LEN: usize = 548;
    pub const STATEFUL_MAX_LEN: usize = 4619;
    const STATELESS_INDICATOR: u8 = 255;

    pub fn new(bytes: Vec<u8>) -> Result<Self, DomainError> {
        let Some(&indicator) = bytes.first() else {
            return Err(DomainError::InvalidSignature("empty".into()));
        };
        let ok = if indicator == Self::STATELESS_INDICATOR {
            bytes.len() == Self::STATELESS_LEN
        } else {
            (Self::STATEFUL_MIN_LEN..=Self::STATEFUL_MAX_LEN).contains(&bytes.len())
        };
        if !ok {
            return Err(DomainError::InvalidSignature(format!(
                "{} bytes does not match its indicator byte {}",
                bytes.len(),
                indicator
            )));
        }
        Ok(Signature(bytes))
    }

    pub fn kind(&self) -> SignatureKind {
        match self.0[0] {
            Self::STATELESS_INDICATOR => SignatureKind::Stateless,
            h => SignatureKind::Stateful { leaf_depth: 255 - h },
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        hex::encode(&self.0)
    }
}

/// What the device reports about one signing operation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignReceipt {
    pub leaf: Option<u64>,
    pub capacity: Option<u64>,
    pub counter_before: Option<u64>,
    pub counter_after: Option<u64>,
    pub sign_ms: Option<u64>,
    pub verify_ms: Option<u64>,
    pub stateless: bool,
}

impl SignReceipt {
    /// The rule the whole project rests on: a stateful signature is only acceptable if the
    /// counter moved forward by exactly one, which the device does before signing.
    pub fn counter_advanced_once(&self) -> bool {
        matches!((self.counter_before, self.counter_after), (Some(b), Some(a)) if a == b + 1)
    }
}

/// A signature produced on the device and independently re-verified on the host.
#[derive(Clone, Debug)]
pub struct SignedMessage {
    pub message: Message,
    pub context: Context,
    pub public_key: PublicKey,
    pub signature: Signature,
    pub receipt: SignReceipt,
    pub host_verified: bool,
}
