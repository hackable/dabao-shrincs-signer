use std::fmt;

/// Everything that can go wrong, in the domain's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    InvalidPublicKey(String),
    InvalidMessage(String),
    InvalidContext(String),
    InvalidSignature(String),
    BoardNotConnected,
    BoardInBootloader,
    NoKeyOnDevice,
    /// The device refused or failed; the text is what the device said.
    Device(String),
    /// A stateful signature came back without the counter moving forward by exactly one.
    CounterNotAdvanced { before: Option<u64>, after: Option<u64> },
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DomainError::InvalidPublicKey(s) => write!(f, "invalid public key: {}", s),
            DomainError::InvalidMessage(s) => write!(f, "invalid message: {}", s),
            DomainError::InvalidContext(s) => write!(f, "invalid context: {}", s),
            DomainError::InvalidSignature(s) => write!(f, "invalid signature: {}", s),
            DomainError::BoardNotConnected => write!(f, "no Dabao found: plug it in"),
            DomainError::BoardInBootloader => write!(f, "the Dabao is in bootloader (PROG) mode: press PROG to boot it"),
            DomainError::NoKeyOnDevice => write!(f, "the board has no key: generate one first"),
            DomainError::Device(s) => write!(f, "{}", s),
            DomainError::CounterNotAdvanced { before, after } => write!(
                f,
                "counter did not advance by exactly one before signing ({:?} -> {:?}): signature rejected",
                before, after
            ),
        }
    }
}

impl std::error::Error for DomainError {}
