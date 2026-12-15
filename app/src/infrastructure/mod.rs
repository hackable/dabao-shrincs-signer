//! Adapters that implement the domain's ports for a real Dabao on USB.
pub mod console_protocol;
pub mod esplora;
pub mod faucet;
pub mod serial_console;

use std::time::Duration;

use crate::domain::ports::{DeviceConnector, DeviceDiscovery, SignerDevice};
use crate::domain::{
    BoardMode, BoardPresence, Context, DomainError, FirmwareInfo, KeyStatus, KeySummary, Message, PublicKey,
    SelftestResult, SignReceipt, Signature, SigningPath,
};
use console_protocol as proto;
use serial_console::SerialConsole;

/// USB vendor ID used by Baochip boards (OpenMoko range).
pub const BAOCHIP_VID: u16 = 0x1d50;
/// Product ID when the Dabao runs Xous with the `dabao-console` app.
pub const PID_APP: u16 = 0x6197;
/// Product ID when the Dabao sits in its boot1 bootloader (PROG mode).
pub const PID_BOOTLOADER: u16 = 0x6196;

pub struct UsbDiscovery;

impl DeviceDiscovery for UsbDiscovery {
    fn discover(&self) -> BoardPresence {
        let mut found = BoardPresence::absent();
        let Ok(ports) = serialport::available_ports() else { return found };
        for p in ports {
            let serialport::SerialPortType::UsbPort(info) = &p.port_type else { continue };
            if info.vid != BAOCHIP_VID {
                continue;
            }
            // macOS lists each device as /dev/tty.* and /dev/cu.*; cu is the right one.
            if cfg!(target_os = "macos") && !p.port_name.starts_with("/dev/cu.") {
                continue;
            }
            let mode = match info.pid {
                PID_APP => BoardMode::Running,
                PID_BOOTLOADER => BoardMode::Bootloader,
                _ => BoardMode::Unknown,
            };
            found = BoardPresence {
                mode,
                port: Some(p.port_name.clone()),
                serial: info.serial_number.clone(),
                product: info.product.clone(),
            };
            if mode == BoardMode::Running {
                break;
            }
        }
        found
    }
}

pub struct DabaoConnector;

impl DeviceConnector for DabaoConnector {
    fn connect(&self, presence: &BoardPresence) -> Result<Box<dyn SignerDevice>, DomainError> {
        let port = presence.port.as_deref().ok_or(DomainError::BoardNotConnected)?;
        Ok(Box::new(DabaoDevice { console: SerialConsole::new(port), transcript: String::new() }))
    }
}

/// A Dabao running dabao-console with the `shrincs` command.
pub struct DabaoDevice {
    console: SerialConsole,
    transcript: String,
}

impl DabaoDevice {
    const QUICK: Duration = Duration::from_secs(10);
    /// keygen and stateless signing take seconds; status re-derives the key after a reboot.
    const SLOW: Duration = Duration::from_secs(180);

    fn exchange(&mut self, cmd: &str, timeout: Duration) -> Result<String, DomainError> {
        let out = self.console.run(cmd, timeout)?;
        self.transcript.push_str(&out);
        Ok(out)
    }
}

impl SignerDevice for DabaoDevice {
    fn firmware(&mut self) -> Result<FirmwareInfo, DomainError> {
        let help = self.exchange("help", Self::QUICK)?;
        let ver = self.exchange("ver xous", Self::QUICK)?;
        Ok(FirmwareInfo { xous_version: proto::xous_version(&ver), has_shrincs: help.contains("shrincs") })
    }

    fn key_status(&mut self) -> Result<KeyStatus, DomainError> {
        let out = self.exchange("shrincs status", Self::SLOW)?;
        proto::check_error(&out)?;
        Ok(proto::key_status(&out))
    }

    fn selftest(&mut self) -> Result<SelftestResult, DomainError> {
        let out = self.exchange("shrincs selftest", Self::SLOW)?;
        Ok(SelftestResult { passed: out.contains("SELFTEST PASS") })
    }

    fn generate_key(&mut self) -> Result<PublicKey, DomainError> {
        let out = self.exchange("shrincs keygen", Self::SLOW)?;
        proto::check_error(&out)?;
        proto::public_key(&out).ok_or_else(|| DomainError::Device("no public key in the board's output".into()))
    }

    fn list_keys(&mut self) -> Result<Vec<KeySummary>, DomainError> {
        let out = self.exchange("shrincs keys", Self::SLOW)?;
        proto::check_error(&out)?;
        Ok(proto::keys(&out))
    }

    fn use_key(&mut self, index: u32) -> Result<PublicKey, DomainError> {
        let out = self.exchange(&format!("shrincs use {}", index), Self::SLOW)?;
        proto::check_error(&out)?;
        proto::public_key(&out).ok_or_else(|| DomainError::Device("no public key in the board's output".into()))
    }

    fn sign(&mut self, message: &Message, context: &Context, path: SigningPath)
        -> Result<(Signature, SignReceipt), DomainError> {
        let out = self.exchange(&proto::sign_command(message, context, path), Self::SLOW)?;
        proto::check_error(&out)?;
        Ok((proto::signature(&out)?, proto::receipt(&out)))
    }

    fn take_transcript(&mut self) -> String {
        std::mem::take(&mut self.transcript)
    }
}
