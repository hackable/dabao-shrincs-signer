//! Transport: one command line out, the board's reply back, over the USB serial console.
use std::io::{Read, Write};
use std::time::{Duration, Instant};

use crate::domain::DomainError;

pub struct SerialConsole {
    port_name: String,
}

impl SerialConsole {
    pub fn new(port_name: &str) -> Self {
        SerialConsole { port_name: port_name.to_string() }
    }

    /// Sends one command and returns everything printed in response. The console echoes the
    /// command after a `[console]` prompt, prints the output, then prints `[console]` again.
    pub fn run(&self, cmd: &str, timeout: Duration) -> Result<String, DomainError> {
        let mut port = serialport::new(&self.port_name, 115_200)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|e| DomainError::Device(format!("cannot open {}: {}", self.port_name, e)))?;
        let mut buf = [0u8; 4096];
        let drain_until = Instant::now() + Duration::from_millis(150);
        while Instant::now() < drain_until {
            let _ = port.read(&mut buf);
        }
        port.write_all(format!("{}\r\n", cmd).as_bytes())
            .map_err(|e| DomainError::Device(format!("write failed: {}", e)))?;
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        loop {
            match port.read(&mut buf) {
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => return Err(DomainError::Device(format!("read failed: {}", e))),
            }
            // Done when the closing prompt arrives: the reply holds the prompt-and-echo line and then
            // a final `[console]`. The echo itself is not matched, because the console can drop
            // characters from long echoed lines.
            if String::from_utf8_lossy(&out).matches("[console]").count() >= 2 {
                break;
            }
            if start.elapsed() > timeout {
                return Err(DomainError::Device(format!("timed out after {} s waiting for `{}`", timeout.as_secs(), cmd)));
            }
        }
        let settle = Instant::now() + Duration::from_millis(100);
        while Instant::now() < settle {
            if let Ok(n) = port.read(&mut buf) {
                out.extend_from_slice(&buf[..n]);
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}
