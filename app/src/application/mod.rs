//! Use cases. Each one opens the device through the ports, does one job and enforces the
//! domain's invariants. No knowledge of serial ports, text protocols or the UI.
use std::sync::Arc;

use crate::domain::bitcoin::{script_pubkey_for_address, Balance, Network, P2mrOutput};
use crate::domain::transaction::{build_spend, Prevout};
use crate::domain::ports::{ChainExplorer, DeviceConnector, DeviceDiscovery, SignerDevice};
use crate::domain::{
    verification, BoardMode, BoardPresence, Context, DomainError, FirmwareInfo, KeyStatus, KeySummary, Message,
    PublicKey, SelftestResult, SignedMessage, SigningPath,
};

/// Every use case returns its result plus the raw device exchange, for the console view.
pub struct WithTranscript<T> {
    pub value: T,
    pub transcript: String,
}

/// A key's receiving address on SHRINCSnet, with its coins if the explorer was reachable.
pub struct AddressView {
    pub address: String,
    pub script_pubkey: Vec<u8>,
    pub leaf_script: Vec<u8>,
    pub balance: Result<Balance, DomainError>,
}

/// A transaction signed on the device and accepted by the network.
pub struct SentTx {
    pub txid: String,
    pub from_address: String,
    pub to_address: String,
    pub amount_sat: u64,
    pub change_sat: u64,
    pub fee_sat: u64,
    pub raw_len: usize,
    pub sighash: Vec<u8>,
    pub signature_len: usize,
    pub receipt: crate::domain::SignReceipt,
}

/// Address and balance for a public key (no device needed).
pub fn address_view(pk: &PublicKey, explorer: &dyn ChainExplorer) -> Result<AddressView, DomainError> {
    let out = P2mrOutput::for_shrincs_key(pk);
    let address = out.address(Network::Shrincsnet)?;
    let balance = explorer.balance(&address);
    Ok(AddressView { script_pubkey: out.script_pubkey(), leaf_script: out.leaf_script, address, balance })
}

#[derive(Clone)]
pub struct SignerService {
    discovery: Arc<dyn DeviceDiscovery>,
    connector: Arc<dyn DeviceConnector>,
}

impl SignerService {
    pub fn new(discovery: Arc<dyn DeviceDiscovery>, connector: Arc<dyn DeviceConnector>) -> Self {
        SignerService { discovery, connector }
    }

    pub fn presence(&self) -> BoardPresence {
        self.discovery.discover()
    }

    fn open(&self) -> Result<(BoardPresence, Box<dyn SignerDevice>), DomainError> {
        let presence = self.discovery.discover();
        match presence.mode {
            BoardMode::Running => {
                let device = self.connector.connect(&presence)?;
                Ok((presence, device))
            }
            BoardMode::Bootloader => Err(DomainError::BoardInBootloader),
            _ => Err(DomainError::BoardNotConnected),
        }
    }

    pub fn board_overview(&self) -> Result<WithTranscript<(BoardPresence, FirmwareInfo)>, DomainError> {
        let (presence, mut device) = self.open()?;
        let firmware = device.firmware()?;
        Ok(WithTranscript { value: (presence, firmware), transcript: device.take_transcript() })
    }

    pub fn key_status(&self) -> Result<WithTranscript<KeyStatus>, DomainError> {
        let (_, mut device) = self.open()?;
        let status = device.key_status()?;
        Ok(WithTranscript { value: status, transcript: device.take_transcript() })
    }

    pub fn selftest(&self) -> Result<WithTranscript<SelftestResult>, DomainError> {
        let (_, mut device) = self.open()?;
        let result = device.selftest()?;
        Ok(WithTranscript { value: result, transcript: device.take_transcript() })
    }

    pub fn generate_key(&self) -> Result<WithTranscript<PublicKey>, DomainError> {
        let (_, mut device) = self.open()?;
        let pk = device.generate_key()?;
        Ok(WithTranscript { value: pk, transcript: device.take_transcript() })
    }

    pub fn list_keys(&self) -> Result<WithTranscript<Vec<KeySummary>>, DomainError> {
        let (_, mut device) = self.open()?;
        let keys = device.list_keys()?;
        Ok(WithTranscript { value: keys, transcript: device.take_transcript() })
    }

    pub fn use_key(&self, index: u32) -> Result<WithTranscript<PublicKey>, DomainError> {
        let (_, mut device) = self.open()?;
        let pk = device.use_key(index)?;
        Ok(WithTranscript { value: pk, transcript: device.take_transcript() })
    }

    /// Spends the active key's largest coin to `to_address`: the board signs the transaction's
    /// signature hash (counter first), the host re-verifies, then it is broadcast.
    pub fn send(
        &self,
        explorer: &dyn ChainExplorer,
        to_address: &str,
        amount_sat: Option<u64>,
        feerate_sat_vb: f64,
    ) -> Result<WithTranscript<SentTx>, DomainError> {
        let to_spk = script_pubkey_for_address(to_address, Network::Shrincsnet)?;
        let (_, mut device) = self.open()?;
        let pk = device.key_status()?.public_key.ok_or(DomainError::NoKeyOnDevice)?;
        let from = P2mrOutput::for_shrincs_key(&pk);
        let from_address = from.address(Network::Shrincsnet)?;
        // One input per transaction (each input would need its own one-time key): prefer the
        // smallest coin that covers the amount, else the largest.
        let mut coins = explorer.utxos(&from_address)?;
        coins.sort_by_key(|u| u.value_sat);
        let need = amount_sat.unwrap_or(0) + 3_000;
        let coin = coins
            .iter()
            .find(|u| u.value_sat >= need)
            .or(coins.last())
            .cloned()
            .ok_or_else(|| DomainError::InvalidMessage(format!("no coins at {}", from_address)))?;
        let input = Prevout { txid: coin.txid, vout: coin.vout, value_sat: coin.value_sat, script_pubkey: from.script_pubkey() };
        let (spend, fee) = build_spend(input, to_spk, amount_sat, from.script_pubkey(), feerate_sat_vb)?;
        let sighash = spend.signature_hash(&from.leaf_script);
        let message = Message::new(sighash.to_vec())?;
        let context = Context::new(Context::BITCOIN_TAPSCRIPT)?;
        let (signature, receipt) = device.sign(&message, &context, SigningPath::Stateful)?;
        if !receipt.counter_advanced_once() {
            return Err(DomainError::CounterNotAdvanced { before: receipt.counter_before, after: receipt.counter_after });
        }
        if !verification::verify(&pk, &message, &context, &signature) {
            return Err(DomainError::InvalidSignature("host verification failed: not broadcasting".into()));
        }
        let raw = spend.serialize_signed(signature.as_bytes(), &from);
        let txid = spend.txid();
        let node_txid = explorer.broadcast(&raw)?;
        if node_txid != txid {
            return Err(DomainError::Device(format!("node reported txid {} but we computed {}", node_txid, txid)));
        }
        Ok(WithTranscript {
            value: SentTx {
                txid,
                from_address,
                to_address: to_address.trim().to_string(),
                amount_sat: spend.outputs[0].value_sat,
                change_sat: spend.outputs.get(1).map(|o| o.value_sat).unwrap_or(0),
                fee_sat: fee,
                raw_len: raw.len(),
                sighash: sighash.to_vec(),
                signature_len: signature.len(),
                receipt,
            },
            transcript: device.take_transcript(),
        })
    }

    /// Sign on the device, then hold the result to the domain's rules:
    /// - a stateful signature must come with the counter advanced by exactly one;
    /// - every signature is re-verified on the host against the device's public key.
    pub fn sign_and_verify(
        &self,
        message: Message,
        context: Context,
        path: SigningPath,
    ) -> Result<WithTranscript<SignedMessage>, DomainError> {
        let (_, mut device) = self.open()?;
        let public_key = device.key_status()?.public_key.ok_or(DomainError::NoKeyOnDevice)?;
        let (signature, receipt) = device.sign(&message, &context, path)?;
        if path.uses_counter() && !receipt.counter_advanced_once() {
            return Err(DomainError::CounterNotAdvanced { before: receipt.counter_before, after: receipt.counter_after });
        }
        let host_verified = verification::verify(&public_key, &message, &context, &signature);
        Ok(WithTranscript {
            value: SignedMessage { message, context, public_key, signature, receipt, host_verified },
            transcript: device.take_transcript(),
        })
    }
}

#[cfg(test)]
mod tests {
    //! Use-case tests with an in-memory fake device (no hardware needed).
    use super::*;
    use crate::domain::{CounterMode, CounterState, SignReceipt, Signature};
    use std::sync::Mutex;

    struct FakeDiscovery(BoardMode);
    impl DeviceDiscovery for FakeDiscovery {
        fn discover(&self) -> BoardPresence {
            BoardPresence { mode: self.0, port: Some("fake".into()), serial: None, product: None }
        }
    }

    /// Replays a real board signature (from ../evidence) with a chosen counter behaviour.
    struct FakeDevice { counter_after: u64 }
    impl SignerDevice for FakeDevice {
        fn firmware(&mut self) -> Result<FirmwareInfo, DomainError> { Ok(FirmwareInfo { xous_version: None, has_shrincs: true }) }
        fn key_status(&mut self) -> Result<KeyStatus, DomainError> {
            let text = include_str!("../../../evidence/2026-12-15_base_bound_key_sign_console.txt");
            Ok(KeyStatus {
                public_key: crate::infrastructure::console_protocol::public_key(text),
                counter: Some(CounterState { mode: CounterMode::Simulated, value: 3, key_base: Some(3), capacity: Some(32) }),
                active: Some((0, 1)),
                note: None,
            })
        }
        fn selftest(&mut self) -> Result<SelftestResult, DomainError> { Ok(SelftestResult { passed: true }) }
        fn generate_key(&mut self) -> Result<PublicKey, DomainError> { Err(DomainError::Device("not in fake".into())) }
        fn list_keys(&mut self) -> Result<Vec<crate::domain::KeySummary>, DomainError> { Ok(vec![]) }
        fn use_key(&mut self, _: u32) -> Result<PublicKey, DomainError> { Err(DomainError::Device("not in fake".into())) }
        fn sign(&mut self, _: &Message, _: &Context, _: SigningPath) -> Result<(Signature, SignReceipt), DomainError> {
            let text = include_str!("../../../evidence/2026-12-15_base_bound_key_sign_console.txt");
            let sig = crate::infrastructure::console_protocol::signature(text)?;
            Ok((sig, SignReceipt { leaf: Some(0), counter_before: Some(3), counter_after: Some(self.counter_after), ..Default::default() }))
        }
        fn take_transcript(&mut self) -> String { String::new() }
    }

    struct FakeConnector(Mutex<u64>);
    impl DeviceConnector for FakeConnector {
        fn connect(&self, _: &BoardPresence) -> Result<Box<dyn SignerDevice>, DomainError> {
            Ok(Box::new(FakeDevice { counter_after: *self.0.lock().unwrap() }))
        }
    }

    fn service(mode: BoardMode, counter_after: u64) -> SignerService {
        SignerService::new(Arc::new(FakeDiscovery(mode)), Arc::new(FakeConnector(Mutex::new(counter_after))))
    }

    fn msg() -> Message {
        // deliberately NOT the message the replayed signature covers
        Message::from_hex("c1d8f1b0e0b5f0f6c6e3a1d2b4b0f9d1e6a7c5b3d2e1f0a9b8c7d6e5f4a3b2c1").unwrap()
    }

    #[test]
    fn refuses_when_board_is_in_bootloader_or_absent() {
        let ctx = Context::new("bitcoin/tapscript").unwrap();
        assert_eq!(service(BoardMode::Bootloader, 4).sign_and_verify(msg(), ctx.clone(), SigningPath::Stateful).err(), Some(DomainError::BoardInBootloader));
        assert_eq!(service(BoardMode::Absent, 4).sign_and_verify(msg(), ctx, SigningPath::Stateful).err(), Some(DomainError::BoardNotConnected));
    }

    #[test]
    fn rejects_a_stateful_signature_if_the_counter_did_not_advance_once() {
        let ctx = Context::new("bitcoin/tapscript").unwrap();
        let err = service(BoardMode::Running, 3).sign_and_verify(msg(), ctx, SigningPath::Stateful).err();
        assert!(matches!(err, Some(DomainError::CounterNotAdvanced { .. })));
    }

    #[test]
    fn host_verification_catches_a_signature_for_a_different_message() {
        // The replayed signature is for a different message, so host verification must fail.
        let ctx = Context::new("bitcoin/tapscript").unwrap();
        let r = service(BoardMode::Running, 4).sign_and_verify(msg(), ctx, SigningPath::Stateful).unwrap();
        assert!(!r.value.host_verified);
    }
}
