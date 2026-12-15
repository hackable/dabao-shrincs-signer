//! Dabao SHRINCS Signer, organised by domain-driven design:
//!
//! - `domain`: the signer's language and rules (public keys, messages, contexts, signatures,
//!   the one-way counter) plus the ports a signing device must provide. No I/O.
//! - `application`: use cases that orchestrate a device through the ports and enforce the
//!   invariants (e.g. the counter must advance before a stateful signature; every signature is
//!   re-verified on the host).
//! - `infrastructure`: adapters for the real world: USB discovery, the serial console and the
//!   text protocol the board's `shrincs` command speaks.
//! - `interface`: the Tauri commands the window calls (DTOs only, no logic).
pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod interface;
