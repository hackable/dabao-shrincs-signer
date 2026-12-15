// Dabao SHRINCS Signer: desktop companion for the Baochip `shrincs` console command.
// The secret key never leaves the board. This app sends commands, reads results and
// independently re-verifies every signature on the host.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use dabao_shrincs_signer::application::SignerService;
use dabao_shrincs_signer::infrastructure::esplora::Esplora;
use dabao_shrincs_signer::infrastructure::faucet::ShrincsnetFaucet;
use dabao_shrincs_signer::infrastructure::{DabaoConnector, UsbDiscovery};
use dabao_shrincs_signer::interface::{self, AppState};

fn main() {
    // Composition root: wire the real USB adapters into the application service.
    let service = SignerService::new(Arc::new(UsbDiscovery), Arc::new(DabaoConnector));
    tauri::Builder::default()
        .manage(AppState {
            service,
            explorer: Arc::new(Esplora::shrincsnet()),
            faucet: Arc::new(ShrincsnetFaucet::new()),
        })
        .invoke_handler(tauri::generate_handler![
            interface::detect_board,
            interface::board_info,
            interface::shrincs_status,
            interface::shrincs_selftest,
            interface::shrincs_keygen,
            interface::shrincs_keys,
            interface::shrincs_use_key,
            interface::shrincs_address,
            interface::shrincs_send,
            interface::shrincs_history,
            interface::shrincs_faucet,
            interface::qr_svg,
            interface::shrincs_sign
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
