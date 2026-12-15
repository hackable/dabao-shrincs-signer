//! Tauri commands: translate between the window's JSON and the application layer. No logic here.
use serde::Serialize;
use tauri::State;

use std::sync::Arc;

use crate::application::{address_view, SignerService};
use crate::domain::ports::{ChainExplorer, Faucet};
use crate::domain::{hex, BoardMode, BoardPresence, Context, CounterMode, DomainError, Message, PublicKey, SigningPath};
use crate::infrastructure::esplora::SHRINCSNET_WEB;

pub struct AppState {
    pub service: SignerService,
    pub explorer: Arc<dyn ChainExplorer>,
    pub faucet: Arc<dyn Faucet>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, DomainError> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct DetectedDto {
    mode: &'static str,
    port: Option<String>,
    serial: Option<String>,
    product: Option<String>,
}

impl From<BoardPresence> for DetectedDto {
    fn from(p: BoardPresence) -> Self {
        DetectedDto {
            mode: match p.mode {
                BoardMode::Running => "app",
                BoardMode::Bootloader => "bootloader",
                BoardMode::Absent => "none",
                BoardMode::Unknown => "unknown",
            },
            port: p.port,
            serial: p.serial,
            product: p.product,
        }
    }
}

#[derive(Serialize)]
pub struct BoardInfoDto {
    detected: DetectedDto,
    xous_version: Option<String>,
    has_shrincs: bool,
    raw: String,
}

#[derive(Serialize, Default)]
pub struct StatusDto {
    active_index: Option<u32>,
    key_count: Option<u32>,
    pubkey: Option<String>,
    mode: String,
    counter: Option<u64>,
    base: Option<u64>,
    used: Option<u64>,
    capacity: Option<u64>,
    left: Option<u64>,
    message: Option<String>,
}

#[derive(Serialize)]
pub struct StatusReply {
    status: StatusDto,
    raw: String,
}

#[derive(Serialize)]
pub struct SelftestReply {
    pass: bool,
    raw: String,
}

#[derive(Serialize)]
pub struct KeygenReply {
    pubkey: String,
    raw: String,
}

#[derive(Serialize)]
pub struct SignInfoDto {
    leaf: Option<u64>,
    capacity: Option<u64>,
    counter_before: Option<u64>,
    counter_after: Option<u64>,
    sign_ms: Option<u64>,
    verify_ms: Option<u64>,
    stateless: bool,
}

#[derive(Serialize)]
pub struct SignReply {
    message: String,
    ctx: String,
    pubkey: String,
    signature: String,
    sig_len: usize,
    info: SignInfoDto,
    host_verified: bool,
    raw: String,
}

#[tauri::command]
pub fn detect_board(state: State<'_, AppState>) -> DetectedDto {
    state.service.presence().into()
}

#[tauri::command]
pub async fn board_info(state: State<'_, AppState>) -> Result<BoardInfoDto, String> {
    let svc = state.service.clone();
    blocking(move || {
        let r = svc.board_overview()?;
        let (presence, fw) = r.value;
        Ok(BoardInfoDto { detected: presence.into(), xous_version: fw.xous_version, has_shrincs: fw.has_shrincs, raw: r.transcript })
    })
    .await
}

#[tauri::command]
pub async fn shrincs_status(state: State<'_, AppState>) -> Result<StatusReply, String> {
    let svc = state.service.clone();
    blocking(move || {
        let r = svc.key_status()?;
        let s = r.value;
        let mut dto = StatusDto {
            active_index: s.active.map(|a| a.0),
            key_count: s.active.map(|a| a.1),
            pubkey: s.public_key.map(|k| k.to_hex()),
            message: s.note,
            ..Default::default()
        };
        if let Some(c) = s.counter {
            dto.mode = match c.mode {
                CounterMode::OneWay => "real one-way counter".into(),
                CounterMode::Simulated => "simulated counter (development)".into(),
            };
            dto.counter = Some(c.value);
            dto.base = c.key_base;
            dto.used = c.used();
            dto.capacity = c.capacity;
            dto.left = c.left();
        }
        Ok(StatusReply { status: dto, raw: r.transcript })
    })
    .await
}

#[tauri::command]
pub async fn shrincs_selftest(state: State<'_, AppState>) -> Result<SelftestReply, String> {
    let svc = state.service.clone();
    blocking(move || {
        let r = svc.selftest()?;
        Ok(SelftestReply { pass: r.value.passed, raw: r.transcript })
    })
    .await
}

#[tauri::command]
pub async fn shrincs_keygen(state: State<'_, AppState>) -> Result<KeygenReply, String> {
    let svc = state.service.clone();
    blocking(move || {
        let r = svc.generate_key()?;
        Ok(KeygenReply { pubkey: r.value.to_hex(), raw: r.transcript })
    })
    .await
}

#[derive(Serialize)]
pub struct KeyDto {
    index: u32,
    fingerprint: String,
    base: u64,
    used: u64,
    left: u64,
    active: bool,
}

#[derive(Serialize)]
pub struct KeysReply {
    keys: Vec<KeyDto>,
    raw: String,
}

#[tauri::command]
pub async fn shrincs_keys(state: State<'_, AppState>) -> Result<KeysReply, String> {
    let svc = state.service.clone();
    blocking(move || {
        let r = svc.list_keys()?;
        let keys = r
            .value
            .into_iter()
            .map(|k| KeyDto { index: k.index, fingerprint: k.fingerprint, base: k.base, used: k.used, left: k.left, active: k.active })
            .collect();
        Ok(KeysReply { keys, raw: r.transcript })
    })
    .await
}

#[tauri::command]
pub async fn shrincs_use_key(state: State<'_, AppState>, index: u32) -> Result<KeygenReply, String> {
    let svc = state.service.clone();
    blocking(move || {
        let r = svc.use_key(index)?;
        Ok(KeygenReply { pubkey: r.value.to_hex(), raw: r.transcript })
    })
    .await
}

/// `mode`: "stateful", "slow" or "stateless". `ctx`: empty means the empty context.
#[tauri::command]
pub async fn shrincs_sign(
    state: State<'_, AppState>,
    message_hex: String,
    ctx: String,
    mode: String,
) -> Result<SignReply, String> {
    let svc = state.service.clone();
    blocking(move || {
        let message = Message::from_hex(&message_hex)?;
        let context = Context::new(&ctx)?;
        let r = svc.sign_and_verify(message, context, SigningPath::parse(&mode))?;
        let s = r.value;
        let rc = s.receipt;
        Ok(SignReply {
            message: s.message.to_hex(),
            ctx: s.context.as_str().to_string(),
            pubkey: s.public_key.to_hex(),
            sig_len: s.signature.len(),
            signature: s.signature.to_hex(),
            info: SignInfoDto {
                leaf: rc.leaf,
                capacity: rc.capacity,
                counter_before: rc.counter_before,
                counter_after: rc.counter_after,
                sign_ms: rc.sign_ms,
                verify_ms: rc.verify_ms,
                stateless: rc.stateless,
            },
            host_verified: s.host_verified,
            raw: r.transcript,
        })
    })
    .await
}

#[derive(Serialize)]
pub struct AddressDto {
    address: String,
    script_pubkey: String,
    leaf_script: String,
    explorer_url: String,
    confirmed_sat: Option<i64>,
    unconfirmed_sat: Option<i64>,
    tx_count: Option<u64>,
    balance_error: Option<String>,
}

/// SHRINCSnet address for a public key, plus its balance from the explorer (read-only; only the
/// public address is sent).
#[tauri::command]
pub async fn shrincs_address(state: State<'_, AppState>, pubkey: String) -> Result<AddressDto, String> {
    let explorer = state.explorer.clone();
    blocking(move || {
        let pk = PublicKey::from_hex(&pubkey)?;
        let v = address_view(&pk, explorer.as_ref())?;
        let (confirmed_sat, unconfirmed_sat, tx_count, balance_error) = match v.balance {
            Ok(b) => (Some(b.confirmed_sat), Some(b.unconfirmed_sat), Some(b.tx_count), None),
            Err(e) => (None, None, None, Some(e.to_string())),
        };
        Ok(AddressDto {
            explorer_url: format!("{}/address/{}", SHRINCSNET_WEB, v.address),
            address: v.address,
            script_pubkey: hex::encode(&v.script_pubkey),
            leaf_script: hex::encode(&v.leaf_script),
            confirmed_sat,
            unconfirmed_sat,
            tx_count,
            balance_error,
        })
    })
    .await
}

#[derive(Serialize)]
pub struct SendDto {
    txid: String,
    explorer_url: String,
    from_address: String,
    to_address: String,
    amount_sat: u64,
    change_sat: u64,
    fee_sat: u64,
    raw_len: usize,
    sighash: String,
    signature_len: usize,
    leaf: Option<u64>,
    counter_before: Option<u64>,
    counter_after: Option<u64>,
    sign_ms: Option<u64>,
    raw: String,
}

/// Spends the active key's coin to `to_address` on SHRINCSnet: signed on the Dabao, verified here,
/// broadcast through the explorer.
#[tauri::command]
pub async fn shrincs_send(
    state: State<'_, AppState>,
    to_address: String,
    amount_sat: Option<u64>,
    feerate: f64,
) -> Result<SendDto, String> {
    let svc = state.service.clone();
    let explorer = state.explorer.clone();
    blocking(move || {
        let r = svc.send(explorer.as_ref(), &to_address, amount_sat, feerate)?;
        let t = r.value;
        Ok(SendDto {
            explorer_url: format!("{}/tx/{}", SHRINCSNET_WEB, t.txid),
            txid: t.txid,
            from_address: t.from_address,
            to_address: t.to_address,
            amount_sat: t.amount_sat,
            change_sat: t.change_sat,
            fee_sat: t.fee_sat,
            raw_len: t.raw_len,
            sighash: hex::encode(&t.sighash),
            signature_len: t.signature_len,
            leaf: t.receipt.leaf,
            counter_before: t.receipt.counter_before,
            counter_after: t.receipt.counter_after,
            sign_ms: t.receipt.sign_ms,
            raw: r.transcript,
        })
    })
    .await
}

#[derive(Serialize)]
pub struct HistoryDto {
    txid: String,
    net_sat: i64,
    confirmed: bool,
    block_time: Option<u64>,
    explorer_url: String,
}

#[tauri::command]
pub async fn shrincs_history(state: State<'_, AppState>, address: String) -> Result<Vec<HistoryDto>, String> {
    let explorer = state.explorer.clone();
    blocking(move || {
        Ok(explorer
            .history(&address)?
            .into_iter()
            .map(|h| HistoryDto {
                explorer_url: format!("{}/tx/{}", SHRINCSNET_WEB, h.txid),
                txid: h.txid,
                net_sat: h.net_sat,
                confirmed: h.confirmed,
                block_time: h.block_time,
            })
            .collect())
    })
    .await
}

/// Requests SHRINCSnet test coins for an address (sends only the address).
#[tauri::command]
pub async fn shrincs_faucet(state: State<'_, AppState>, address: String) -> Result<String, String> {
    let faucet = state.faucet.clone();
    blocking(move || faucet.request_coins(&address)).await
}

/// QR code (SVG) for showing an address.
#[tauri::command]
pub fn qr_svg(text: String) -> Result<String, String> {
    let code = qrcode::QrCode::new(text.to_uppercase().as_bytes()).map_err(|e| e.to_string())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(qrcode::render::svg::Color("#111111"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}
