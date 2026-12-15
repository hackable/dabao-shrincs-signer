//! Anti-corruption layer: the `shrincs` console command's text protocol, translated into domain
//! types. Everything that knows about `SHRINCS SIGLEN`, `[console]` prompts or "none" lives here.
use crate::domain::{
    hex, Context, CounterMode, CounterState, DomainError, KeyStatus, KeySummary, Message, PublicKey, SignReceipt,
    Signature, SigningPath,
};

// ---------- commands ----------

pub fn sign_command(message: &Message, context: &Context, path: SigningPath) -> String {
    let verb = match path {
        SigningPath::Stateful => "sign",
        SigningPath::StatefulWithPause => "signslow",
        SigningPath::Stateless => "signsl",
    };
    let ctx = if context.is_empty() { "none" } else { context.as_str() };
    format!("shrincs {} {} {}", verb, message.to_hex(), ctx)
}

// ---------- parsing ----------

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.find(marker).map(|i| l[i + marker.len()..].trim()))
}

fn num_after(line: &str, marker: &str) -> Option<u64> {
    let i = line.find(marker)? + marker.len();
    line[i..].trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// `SHRINCS ERROR ...` lines become device errors.
pub fn check_error(text: &str) -> Result<(), DomainError> {
    match after(text, "SHRINCS ERROR ") {
        Some(e) => Err(DomainError::Device(e.to_string())),
        None => Ok(()),
    }
}

/// The key may follow the marker on the same line or after a line break (the console sometimes
/// wraps it), so skip any whitespace before reading 96 hex digits.
pub fn public_key(text: &str) -> Option<PublicKey> {
    let i = text.find("SHRINCS PUBKEY")? + "SHRINCS PUBKEY".len();
    let hex: String = text[i..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    PublicKey::from_hex(hex.get(..96)?).ok()
}

pub fn key_status(text: &str) -> KeyStatus {
    let counter = text.lines().find(|l| l.contains("counter") && l.contains("value")).and_then(|line| {
        Some(CounterState {
            mode: if line.contains("REAL") { CounterMode::OneWay } else { CounterMode::Simulated },
            value: num_after(line, "value")?,
            key_base: num_after(line, "key base"),
            capacity: num_after(line, " of "),
        })
    });
    let note = text
        .lines()
        .find(|l| l.contains("no key stored") || l.contains("refusing"))
        .map(|l| l.trim().to_string());
    let active = text.lines().find_map(|l| {
        let i = l.find("SHRINCS ACTIVE ")? + "SHRINCS ACTIVE ".len();
        let mut it = l[i..].split_whitespace();
        let idx = it.next()?.parse().ok()?;
        it.next()?; // "of"
        let count = it.next()?.parse().ok()?;
        Some((idx, count))
    });
    KeyStatus { public_key: public_key(text), counter, active, note }
}

/// `SHRINCS KEY <i> fp <hex> base <b> used <u> left <l> [active]`, one line per key.
pub fn keys(text: &str) -> Vec<KeySummary> {
    text.lines()
        .filter_map(|l| {
            let i = l.find("SHRINCS KEY ")? + "SHRINCS KEY ".len();
            let t: Vec<&str> = l[i..].split_whitespace().collect();
            if t.len() < 9 || t[1] != "fp" || t[3] != "base" || t[5] != "used" || t[7] != "left" {
                return None;
            }
            Some(KeySummary {
                index: t[0].parse().ok()?,
                fingerprint: t[2].chars().take_while(|c| c.is_ascii_hexdigit()).collect(),
                base: t[4].parse().ok()?,
                used: t[6].parse().ok()?,
                left: t[8].trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?,
                active: t.get(9).map(|w| w.starts_with("active")).unwrap_or(false),
            })
        })
        .collect()
}

pub fn xous_version(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.find("Xous version:").map(|i| l[i + 13..].trim().to_string()))
}

/// Reassembles `SHRINCS SIGLEN n` + numbered `SHRINCS SIG i <hex>` lines (the console drops output
/// beyond about 1 KB per print, so the board sends 64-byte lines).
pub fn signature(text: &str) -> Result<Signature, DomainError> {
    let n: usize = after(text, "SHRINCS SIGLEN ")
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| DomainError::Device("no SIGLEN line in the board's output".into()))?;
    let mut parts: Vec<(usize, String)> = Vec::new();
    for line in text.lines() {
        if let Some(i) = line.find("SHRINCS SIG ") {
            let mut it = line[i + "SHRINCS SIG ".len()..].split_whitespace();
            if let (Some(idx), Some(h)) = (it.next(), it.next()) {
                if let Ok(idx) = idx.parse::<usize>() {
                    parts.push((idx, h.chars().take_while(|c| c.is_ascii_hexdigit()).collect()));
                }
            }
        }
    }
    parts.sort_by_key(|p| p.0);
    if parts.iter().enumerate().any(|(i, p)| p.0 != i) {
        return Err(DomainError::Device("signature lines missing or out of order".into()));
    }
    let bytes = hex::decode(&parts.iter().map(|p| p.1.as_str()).collect::<String>())
        .ok_or_else(|| DomainError::Device("bad signature hex".into()))?;
    if bytes.len() != n {
        return Err(DomainError::Device(format!("signature incomplete: {} of {} bytes", bytes.len(), n)));
    }
    Signature::new(bytes)
}

pub fn receipt(text: &str) -> SignReceipt {
    let mut r = SignReceipt::default();
    if let Some(line) = text.lines().find(|l| l.contains("stateful leaf")) {
        r.leaf = num_after(line, "stateful leaf");
        r.capacity = num_after(line, " of ");
        r.counter_before = num_after(line, "counter");
        r.counter_after = num_after(line, "->");
        r.sign_ms = num_after(line, "sign");
        r.verify_ms = num_after(line, "verify");
    } else if let Some(line) = text.lines().find(|l| l.contains("stateless,")) {
        r.stateless = true;
        r.sign_ms = num_after(line, "sign");
        r.verify_ms = num_after(line, "verify");
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{verification, SignatureKind};

    // A real capture from the board (keygen, status, sign), saved in ../evidence.
    const CAPTURE: &str = include_str!("../../../evidence/2026-12-15_base_bound_key_sign_console.txt");

    #[test]
    fn parses_a_real_board_capture_and_the_signature_verifies() {
        check_error(CAPTURE).unwrap();
        let status = key_status(CAPTURE);
        let pk = status.public_key.expect("public key");
        assert!(pk.to_hex().starts_with("88c6e3db"));
        let sig = signature(CAPTURE).unwrap();
        assert_eq!(sig.len(), 548);
        assert_eq!(sig.kind(), SignatureKind::Stateful { leaf_depth: 1 });
        let r = receipt(CAPTURE);
        assert_eq!((r.leaf, r.counter_before, r.counter_after), (Some(0), Some(3), Some(4)));
        assert!(r.counter_advanced_once());
        // the message signed in that session was sha256("base-bound key signature")
        let digest = sha256_hex(b"base-bound key signature");
        let msg = Message::from_hex(&digest).unwrap();
        let ctx = Context::new(Context::BITCOIN_TAPSCRIPT).unwrap();
        assert!(verification::verify(&pk, &msg, &ctx, &sig));
        assert!(!verification::verify(&pk, &msg, &Context::new("").unwrap(), &sig));
    }

    #[test]
    fn parses_key_list_and_active_line() {
        let text = "SHRINCS KEY 0 fp 88c6e3db9bcd21a65c279696e155ab79 base 3 used 2 left 30\n\
                    SHRINCS KEY 1 fp 0011223344556677889900aabbccddee base 5 used 0 left 32 active\n";
        let k = keys(text);
        assert_eq!(k.len(), 2);
        assert!(!k[0].active && k[1].active);
        assert_eq!((k[0].base, k[0].used, k[0].left), (3, 2, 30));
        let s = key_status("SHRINCS ACTIVE 1 of 2\nsimulated counter (development): value 5, key base 5, used 0 of 32, left 32");
        assert_eq!(s.active, Some((1, 2)));
    }

    #[test]
    fn public_key_after_a_line_break() {
        let pk = "88c6e3db9bcd21a65c279696e155ab79343966dc2c0738078c3208da6857a6ad4e8d587e10384eb7d9a934abe894d7f5";
        assert!(public_key(&format!("SHRINCS PUBKEY {}\n", pk)).is_some());
        assert_eq!(public_key(&format!("shrincs status\nSHRINCS PUBKEY\r\n{}\nSHRINCS ACTIVE 0 of 2", pk)).unwrap().to_hex(), pk);
    }

    #[test]
    fn device_errors_surface() {
        assert!(check_error("SHRINCS ERROR no key stored: run `shrincs keygen`").is_err());
    }

    #[test]
    fn sign_command_maps_empty_context_to_none() {
        let m = Message::new(vec![0xab; 32]).unwrap();
        let cmd = sign_command(&m, &Context::new("").unwrap(), SigningPath::Stateless);
        assert!(cmd.starts_with("shrincs signsl abab") && cmd.ends_with(" none"));
    }

    fn sha256_hex(data: &[u8]) -> String {
        // test-only: use the system's shasum to avoid an extra dependency
        let out = std::process::Command::new("shasum")
            .args(["-a", "256"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                use std::io::Write;
                c.stdin.take().unwrap().write_all(data)?;
                c.wait_with_output()
            })
            .unwrap();
        String::from_utf8(out.stdout).unwrap()[..64].to_string()
    }
}
