# Dabao SHRINCS signer

**Post-quantum Bitcoin signing on open silicon.** SHRINCS ([BIP 363](https://github.com/bitcoin/bips/pull/2407))
signatures made on a Baochip-1x, with one-time keys guarded by the chip's one-way counter.

Built for CrossBar's Dabao Hackathon, December 2026.

https://github.com/user-attachments/assets/b47d78af-e6fa-4c57-80bb-8a9e6fa4724c

**Demo video (2:39)**, also as a [full-quality 1080p download](https://github.com/hackable/dabao-shrincs-signer/releases/latest/download/dabao-shrincs-demo.mp4):
a short story intro, then a live run where the desktop app drives the Dabao to sign a SHRINCSnet transaction.
The live part is a screen recording; the narration is a synthetic voice.

## Screenshots

From the recorded run on the board (Dec 15, 2026). Keys, signatures, counter values and timings come from
the Dabao; balances and fees come from the SHRINCSnet explorer. The counter here is the simulated one (see Limits).

| | |
|---|---|
| ![Device page: self-test on the chip matches the reference, SELFTEST PASS](docs/screenshots/device-selftest.jpg) | ![Receive page: SHRINCSnet P2MR address and QR code for key #0](docs/screenshots/receive.jpg) |
| **Device.** The board's self-test: SHRINCS key and signature match the reference byte for byte (keygen 7.7 s, sign 412 ms, verify 6 ms). | **Receive.** A SHRINCSnet address (P2MR, `<key> OP_CHECKSHRINCS`) for a key that lives on the board. |
| ![Send step 1: recipient address](docs/screenshots/send-recipient.jpg) | ![Send step 2: amount and fee](docs/screenshots/send-amount.jpg) |
| **Send 1.** Recipient: a second key on the same board. | **Send 2.** 100,000 sat, medium fee, change back to key #0. |
| ![Send step 3: signing on the Dabao](docs/screenshots/send-signing.jpg) | ![Send step 4: transaction sent and accepted](docs/screenshots/send-done.jpg) |
| **Send 3.** The board advances its counter, saves it, then signs. | **Send 4.** Accepted by SHRINCSnet: one-time key 7, counter 10 → 11, 660-byte signature in 410 ms ([tx](https://mempool.shrincsnet.com/tx/4e8fd5f6f0f7290a5995b10fe6e9b2e39b99f536d9d95e5eab479ef5dce5863c)). |
| ![Portfolio: balance, accounts with one-time keys left, latest operations](docs/screenshots/portfolio.jpg) | |
| **Portfolio.** Balance, each key's one-time keys left, and the operations. | |

## Why

SHRINCS gives Bitcoin compact hash-based signatures (from 548 bytes) by using **one-time keys**. Sign twice
with the same one-time key and anyone can forge, so the signer must never lose track of which keys it has
used, even across crashes, restores and power cuts.

The Baochip-1x has on-die **one-way counters**: values that can only go up. The board uses one as its signing
state:

1. read the counter, which picks the next one-time key;
2. **advance it and confirm the write before signing**;
3. sign, check the signature on the chip, then release it.

A power cut can waste a one-time key. It can never cause one to be reused.

## Results

Measured on the Dabao (CPU at 350 MHz, as set by its boot1; software SHA-256):

| | |
|---|---|
| Matches the BIP 363 reference | byte for byte (`shrincs selftest`) |
| Keygen, 32 stateful signatures per key | 7.6 s |
| Stateful sign / verify | 0.41 s / 6 ms, 548 B |
| Stateless sign / verify | 42.3 s / 39 ms, 5,777 B |
| Real Bitcoin-style transaction | [accepted on SHRINCSnet](https://mempool.shrincsnet.com/tx/ef861e61df2599a32adeaf2b68f7e12c57c4e5ad04f299112389ef2afa02bc58) |

Every board signature also verifies under the unmodified Python reference. Console captures and the raw
transaction are in [`evidence/`](evidence/).

## What's in the repo

| Path | What it is |
|---|---|
| [`shrincs.patch`](shrincs.patch) | Adds a `shrincs` command to the Dabao's Xous console app, in Rust |
| [`app/`](app/) | Desktop wallet (Tauri, Rust and React): portfolio, receive, send, history, device |
| [`vectors/`](vectors/) | SHRINCS reference test vectors and a checker (17/17 match) |
| [`host/`](host/) | Reference signature verifier and the first SHRINCSnet spend tool |
| [`evidence/`](evidence/) | Board console captures and the accepted transaction |
| [`docs/`](docs/) | Screenshots from the recorded run and the video thumbnail |

**On the board:** `selftest`, `keygen` (adds a key; earlier keys are kept), `keys`, `use <n>`,
`sign <hex>` (stateful), `signslow` (5 s pause for a pulled-cable test), `signsl` (stateless) and `status`.

**On the computer:** the app derives each key's P2MR address (BIP 360, script `<key> OP_CHECKSHRINCS`).
To send, it builds the transaction, the Dabao signs it, the app verifies the signature and broadcasts.
**The secret key never leaves the board.**

**Chip features used:** one-way counters, TRNG, RRAM key storage, Xous with the MMU.

## Build and run

Needs Rust and Node.js; tested on macOS.

```sh
bash setup.sh                       # fetch xous-core, apply the patch, build the firmware
# Hold PROG while plugging in the Dabao, then copy the three files:
cp -X xous-core/target/riscv32imac-unknown-xous-elf/release/{loader,xous,apps}.uf2 /Volumes/BAOCHIP/
# Eject the drive and press PROG.

cd app/ui && npm install && npm run build && cd .. && cargo run    # desktop app
```

Flashing developer-signed firmware permanently erases the board's factory secrets.
If macOS reports `tapi error: malformed file`, prefix the commands with
`SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk`.

Tests: `cd app && cargo test`, and
`cargo run --release --manifest-path vectors/check/Cargo.toml -- vectors/authors_keygen.csv vectors/authors_signatures_valid.csv`.

## Limits

- **Developer build.** Anyone can flash firmware that ignores the counter, so it protects against accidents
  (power cuts, restores, bugs), not against hostile firmware.
- **Simulated counter by default.** The hardware one-way counter is behind the `shrincs-real-owc` feature,
  because its increments are permanent.
- **Seed.** The seed is generated on the chip and never leaves it, but it is stored unencrypted and there is
  no backup yet. Production would encrypt it with the chip's keys and back it up on a device screen.
- **Drafts.** BIP 363, `OP_CHECKSHRINCS` and P2MR are drafts, and none is active on Bitcoin. SHRINCSnet coins
  have no value. Nothing here has been audited.

## Compared with other signers

Blockstream measured SLH-DSA signing at about 65 s on a Trezor Safe 3 and 120 s on a Ledger. 21 Fruits runs
SHRINCS on an ESP32-P4 (1.5–4.1 s stateless). The bigger difference is where the signing state lives: in
closed secure-element storage on a Ledger, in flash on a Trezor, and on the Dabao in a one-way counter built
into silicon with published RTL. The app talks to its signer through a single interface, so a Trezor or Ledger
port would mean one new adapter plus firmware work on the device.

## Credits

[xous-core](https://github.com/betrusted-io/xous-core) ·
[`shrincs` crate](https://github.com/yuvadm/shrincs) (MIT) ·
[SHRINCS reference](https://github.com/SHRINCS/shrincs-bip) (CC0/MIT) ·
Bitcoin Core test framework (MIT, in `host/vendor/`) ·
test vectors via [21Fruits/shrincs-c](https://github.com/21Fruits/shrincs-c) · SHRINCSnet ·
video narration by [Kokoro-82M](https://github.com/thewh1teagle/kokoro-onnx) (Apache-2.0).

Our code: MIT OR Apache-2.0. Vendored files keep their own licences.
