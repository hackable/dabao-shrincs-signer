/// Whether a Dabao is attached and what it is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoardMode {
    /// Running Xous with the console app: ready to sign.
    Running,
    /// In the boot1 bootloader (PROG mode): ready to be flashed.
    Bootloader,
    Absent,
    Unknown,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BoardPresence {
    pub mode: BoardMode,
    pub port: Option<String>,
    pub serial: Option<String>,
    pub product: Option<String>,
}

impl BoardPresence {
    pub fn absent() -> Self {
        BoardPresence { mode: BoardMode::Absent, port: None, serial: None, product: None }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FirmwareInfo {
    pub xous_version: Option<String>,
    pub has_shrincs: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SelftestResult {
    /// The board reproduced the SHRINCS reference vector byte for byte.
    pub passed: bool,
}
