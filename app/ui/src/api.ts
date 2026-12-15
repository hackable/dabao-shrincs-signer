// Typed wrappers for the Rust commands (app/src/interface). The secret key never reaches here.
import { invoke } from '@tauri-apps/api/core'

export type BoardMode = 'app' | 'bootloader' | 'none' | 'unknown'

export interface Detected {
  mode: BoardMode
  port: string | null
  serial: string | null
  product: string | null
}

export interface BoardInfo {
  detected: Detected
  xous_version: string | null
  has_shrincs: boolean
  raw: string
}

export interface KeyStatus {
  active_index: number | null
  key_count: number | null
  pubkey: string | null
  mode: string
  counter: number | null
  base: number | null
  used: number | null
  capacity: number | null
  left: number | null
  message: string | null
}

export interface SignInfo {
  leaf: number | null
  capacity: number | null
  counter_before: number | null
  counter_after: number | null
  sign_ms: number | null
  verify_ms: number | null
  stateless: boolean
}

export interface SignReply {
  message: string
  ctx: string
  pubkey: string
  signature: string
  sig_len: number
  info: SignInfo
  host_verified: boolean
  raw: string
}

export interface KeySummary {
  index: number
  fingerprint: string
  base: number
  used: number
  left: number
  active: boolean
}

export interface AddressInfo {
  address: string
  script_pubkey: string
  leaf_script: string
  explorer_url: string
  confirmed_sat: number | null
  unconfirmed_sat: number | null
  tx_count: number | null
  balance_error: string | null
}

export interface SendResult {
  txid: string
  explorer_url: string
  from_address: string
  to_address: string
  amount_sat: number
  change_sat: number
  fee_sat: number
  raw_len: number
  sighash: string
  signature_len: number
  leaf: number | null
  counter_before: number | null
  counter_after: number | null
  sign_ms: number | null
  raw: string
}

export interface HistoryItem {
  txid: string
  net_sat: number
  confirmed: boolean
  block_time: number | null
  explorer_url: string
}

export type SigningPath = 'stateful' | 'slow' | 'stateless'

export const api = {
  detect: () => invoke<Detected>('detect_board'),
  boardInfo: () => invoke<BoardInfo>('board_info'),
  status: () => invoke<{ status: KeyStatus; raw: string }>('shrincs_status'),
  selftest: () => invoke<{ pass: boolean; raw: string }>('shrincs_selftest'),
  keygen: () => invoke<{ pubkey: string; raw: string }>('shrincs_keygen'),
  keys: () => invoke<{ keys: KeySummary[]; raw: string }>('shrincs_keys'),
  address: (pubkey: string) => invoke<AddressInfo>('shrincs_address', { pubkey }),
  send: (toAddress: string, amountSat: number | null, feerate: number) =>
    invoke<SendResult>('shrincs_send', { toAddress, amountSat, feerate }),
  history: (address: string) => invoke<HistoryItem[]>('shrincs_history', { address }),
  faucet: (address: string) => invoke<string>('shrincs_faucet', { address }),
  qr: (text: string) => invoke<string>('qr_svg', { text }),
  useKey: (index: number) => invoke<{ pubkey: string; raw: string }>('shrincs_use_key', { index }),
  sign: (messageHex: string, ctx: string, mode: SigningPath) =>
    invoke<SignReply>('shrincs_sign', { messageHex, ctx, mode }),
}

/** Public keys seen this far, by fingerprint (first 16 bytes), so every key's address can be shown. */
export const knownKeys = {
  all(): Record<string, string> {
    try { return JSON.parse(localStorage.getItem('shrincs-pubkeys') || '{}') } catch { return {} }
  },
  remember(pubkey: string | null | undefined) {
    if (!pubkey || pubkey.length !== 96) return
    const m = knownKeys.all()
    m[pubkey.slice(0, 32)] = pubkey
    localStorage.setItem('shrincs-pubkeys', JSON.stringify(m))
  },
}

export function formatSats(s: number | null | undefined): string {
  if (s == null) return '–'
  return `${(s / 1e8).toFixed(8)} BTC (${s.toLocaleString('en-US')} sat)`
}

/** Text is hashed with SHA-256 here; `0x…` input is used as raw hex. */
export async function messageToHex(input: string): Promise<string> {
  const v = input.trim()
  if (/^0x([0-9a-fA-F]{2})+$/.test(v)) return v.slice(2).toLowerCase()
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(v))
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('')
}
